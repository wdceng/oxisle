//! A step: a command in its own process group, waited for. A TERM, INT or
//! HUP to this process, or the step's deadline, stops the group and every
//! process the step started, collected before the first signal.

use std::{
    env,
    ffi::OsStr,
    os::unix::process::{CommandExt, ExitStatusExt},
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use rustix::process::{
    Pid, Signal, kill_process, kill_process_group, test_kill_process, test_kill_process_group,
};
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};

/// How often a wait looks at its step, the signals and the clock.
pub const TICK: Duration = Duration::from_millis(100);
/// How long a stopped step has to end after its TERM, before its KILL.
pub const GRACE: Duration = Duration::from_secs(10);
/// What `cargo run` sets for the xtask, never passed on to its steps.
const FROM_CARGO_RUN: [&str; 7] = [
    "CARGO",
    "CARGO_MANIFEST_DIR",
    "CARGO_MANIFEST_PATH",
    "CARGO_PRIMARY_PACKAGE",
    "CARGO_BIN_NAME",
    "CARGO_CRATE_NAME",
    "DYLD_FALLBACK_LIBRARY_PATH",
];

/// Set by a TERM, an INT or a HUP, read by every wait.
static STOP: AtomicBool = AtomicBool::new(false);
/// The signals' handlers, set once.
static WATCHED: OnceLock<Result<(), String>> = OnceLock::new();

/// How a step ended.
#[derive(Debug)]
#[must_use]
pub enum Outcome {
    /// On its own, with its status.
    Exited(ExitStatus),
    /// By a TERM, an INT or a HUP to this process.
    Stopped,
    /// At its deadline.
    OutOfTime,
}

impl Outcome {
    /// The exit code it stands for: the step's own, 130 stopped, 124 out of
    /// time; a step a signal ended 128 and the signal.
    pub fn code(&self) -> u8 {
        match self {
            Self::Exited(status) => match (status.code(), status.signal()) {
                (Some(code), _) => u8::try_from(code).unwrap_or(1),
                (None, Some(signal)) => u8::try_from(128 + signal).unwrap_or(1),
                (None, None) => 1,
            },
            Self::Stopped => 130,
            Self::OutOfTime => 124,
        }
    }
}

/// A command as every step and call here starts it: without what `cargo
/// run` set for the xtask, nor the hop's mark.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    for (key, _) in env::vars_os() {
        if let Some(key) = key.to_str()
            && (FROM_CARGO_RUN.contains(&key) || key.starts_with("CARGO_PKG_"))
        {
            command.env_remove(key);
        }
    }
    command.env_remove(crate::hop::MARK);
    command
}

/// A command the project's settings give (`&["e2e/run.sh"]`), run in its
/// root: a program with a `/` taken from the root, else from the PATH;
/// `None` for an empty one.
pub fn project_command(root: &Path, argv: &[&str]) -> Option<Command> {
    let (program, args) = argv.split_first()?;
    let mut project = if program.contains('/') {
        command(root.join(program))
    } else {
        command(program)
    };
    project.args(args).current_dir(root);
    Some(project)
}

/// TERM, INT and HUP caught from here on: each sets the stop every wait
/// reads, so a step in its own group is stopped too.
pub fn watch_signals() -> Result<()> {
    WATCHED
        .get_or_init(|| {
            for signal in [SIGTERM, SIGINT, SIGHUP] {
                signal_hook::flag::register(signal, &STOP).map_err(|error| error.to_string())?;
            }
            Ok(())
        })
        .clone()
        .map_err(anyhow::Error::msg)
        .context("the TERM, INT and HUP handlers not set")
}

/// Whether a program is on the PATH.
pub fn on_path(program: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    env::var_os("PATH").is_some_and(|path| {
        env::split_paths(&path).any(|dir| {
            std::fs::metadata(dir.join(program))
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
    })
}

/// A command run quietly to its end: whether it succeeded.
pub fn quiet(program: &str, args: &[&str]) -> bool {
    command(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// curl run quietly within 10 s, `config` on its input (`-K -`: what must
/// stay off the process list, a password, a cookie): whether it succeeded,
/// and what it printed.
pub fn curl(args: &[&str], config: Option<&str>) -> std::io::Result<(bool, String)> {
    use std::io::Write;
    let mut curl = command("curl");
    curl.args(["-s", "--max-time", "10"])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    match config {
        Some(_) => curl.args(["-K", "-"]).stdin(Stdio::piped()),
        None => curl.stdin(Stdio::null()),
    };
    let mut child = curl.spawn()?;
    if let (Some(config), Some(mut input)) = (config, child.stdin.take()) {
        input.write_all(config.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    ))
}

/// A process's working folder, as lsof names it.
pub fn cwd_of(pid: u32) -> Option<std::path::PathBuf> {
    let out = command("lsof")
        .args(["-a", "-p", &pid.to_string(), "-d", "cwd", "-Fn"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|line| line.strip_prefix('n'))
        .map(std::path::PathBuf::from)
}

/// Whether `text` goes into a shell line as it is: not empty, no leading
/// `-`, each character a letter, a digit or one of `extra`.
pub fn plain(text: &str, extra: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('-')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

/// `remote`, a shell line, run from home on the Mac `host` (its ssh host):
/// over ssh, or on this Mac itself in zsh, as ssh would, its own name maybe
/// not resolving; there a login's environment alone and a group of its own.
pub fn on_host(host: &str, remote: &str) -> Result<(), String> {
    let mut start = if crate::log::mac_of().eq_ignore_ascii_case(host) {
        let home = crate::log::home().map_err(|error| error.to_string())?;
        let mut zsh = command("zsh");
        zsh.args(["-c", remote])
            .current_dir(home)
            .env_clear()
            .envs(env::vars_os().filter(|(name, _)| {
                [
                    "HOME",
                    "PATH",
                    "USER",
                    "LOGNAME",
                    "SHELL",
                    "LANG",
                    "TMPDIR",
                    "SSH_AUTH_SOCK",
                ]
                .iter()
                .any(|kept| name == kept)
            }))
            .process_group(0);
        zsh
    } else {
        let mut ssh = command("ssh");
        ssh.args([host, remote]);
        ssh
    };
    let status = start
        .stdin(Stdio::null())
        .status()
        .map_err(|error| format!("{host}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("not started on {host} ({status})"))
    }
}

/// The Mac kept awake while this process runs: caffeinate on its pid,
/// stopped when dropped; nothing where there is no caffeinate.
pub struct Awake(Option<Child>);

/// This Mac kept awake (display, idle, disk, system, user) until the
/// guard drops or this process ends.
pub fn kept_awake() -> Awake {
    Awake(
        command("caffeinate")
            .args(["-dimsu", "-w", &std::process::id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok(),
    )
}

impl Drop for Awake {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            child.kill().ok();
            child.wait().ok();
        }
    }
}

/// Whether a TERM, an INT or a HUP came.
pub fn stopped() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// The command run as a step, within `limit` where one is given; its input
/// none, as a shell script's background job.
pub fn run(command: &mut Command, limit: Option<Duration>) -> Result<Outcome> {
    run_with(command, limit, None)
}

/// The same, `first` done where a stop comes, the step then given the
/// grace to end on it before its TERM (a container sent its own signal).
pub fn run_with(
    command: &mut Command,
    limit: Option<Duration>,
    first: Option<&dyn Fn()>,
) -> Result<Outcome> {
    watch_signals()?;
    if stopped() {
        return Ok(Outcome::Stopped);
    }
    let deadline = match limit {
        Some(limit) => Some(
            Instant::now()
                .checked_add(limit)
                .context("the time limit is too long")?,
        ),
        None => None,
    };
    let mut child = command
        .process_group(0)
        .stdin(Stdio::null())
        .spawn()
        .with_context(|| format!("{} did not start", command.get_program().display()))?;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Outcome::Exited(status));
        }
        if stopped() {
            if let Some(first) = first {
                first();
                let end = Instant::now() + GRACE;
                while child.try_wait()?.is_none() && Instant::now() < end {
                    thread::sleep(TICK);
                }
            }
            stop(&mut child)?;
            return Ok(Outcome::Stopped);
        }
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            stop(&mut child)?;
            return Ok(Outcome::OutOfTime);
        }
        thread::sleep(TICK);
    }
}

/// The step, its group and every process under it, stopped and waited for:
/// a TERM, then a KILL to those still there after the grace, the step
/// itself gone or not.
pub fn stop(child: &mut Child) -> Result<()> {
    let tree = tree_of(child.id());
    signal_all(Some(child.id()), &tree, Signal::TERM);
    let end = Instant::now() + GRACE;
    let mut ended = false;
    while Instant::now() < end {
        ended = ended || child.try_wait()?.is_some();
        if ended && !any_alive(child.id(), &tree) {
            return Ok(());
        }
        thread::sleep(TICK);
    }
    signal_all(Some(child.id()), &tree, Signal::KILL);
    child.wait()?;
    Ok(())
}

/// Whether the group or a process of the tree is still there.
fn any_alive(group: u32, tree: &[u32]) -> bool {
    pid(group).is_some_and(|group| test_kill_process_group(group).is_ok())
        || tree
            .iter()
            .filter_map(|&process| pid(process))
            .any(|process| test_kill_process(process).is_ok())
}

/// How a step that did not start ends, as bash: 127 for a command not
/// found, 126 for one that cannot run; `None` for any other error.
pub fn not_started(error: &anyhow::Error) -> Option<u8> {
    match error
        .chain()
        .find_map(|cause| cause.downcast_ref::<std::io::Error>())
        .map(std::io::Error::kind)
    {
        Some(std::io::ErrorKind::NotFound) => Some(127),
        Some(std::io::ErrorKind::PermissionDenied) => Some(126),
        _ => None,
    }
}

/// A process and every process under it sent a TERM, as the shell's
/// `stop_tree`; the caller waits for its own child.
pub fn stop_tree(leader: u32) {
    let mut tree = tree_of(leader);
    tree.push(leader);
    signal_all(None, &tree, Signal::TERM);
}

/// A TERM to the process alone, which ends its own steps as a stop does.
pub(crate) fn term(leader: u32) {
    if let Some(leader) = pid(leader) {
        kill_process(leader, Signal::TERM).ok();
    }
}

/// The signal to a step's group where there is one, and to each process
/// found under it.
fn signal_all(group: Option<u32>, tree: &[u32], signal: Signal) {
    // An error here is a process already gone: nothing left to stop.
    if let Some(group) = group.and_then(pid) {
        kill_process_group(group, signal).ok();
    }
    for process in tree.iter().filter_map(|&process| pid(process)) {
        kill_process(process, signal).ok();
    }
}

/// Every process under `leader`, in its group or not, from one `ps`
/// snapshot of every process and its parent.
fn tree_of(leader: u32) -> Vec<u32> {
    let parents: Vec<(u32, u32)> = command("ps")
        .args(["-A", "-o", "pid=,ppid="])
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter_map(|line| {
                    let mut words = line.split_whitespace().map(str::parse);
                    match (words.next(), words.next()) {
                        (Some(Ok(process)), Some(Ok(parent))) => Some((process, parent)),
                        _ => None,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let mut found = Vec::new();
    let mut next = vec![leader];
    while let Some(parent) = next.pop() {
        for &(process, _) in parents.iter().filter(|&&(_, of)| of == parent) {
            next.push(process);
            found.push(process);
        }
    }
    found
}

/// A process id as rustix takes it.
fn pid(process: u32) -> Option<Pid> {
    i32::try_from(process).ok().and_then(Pid::from_raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_projects_command_runs_from_its_root() {
        let root = Path::new("/the/project");
        assert!(project_command(root, &[]).is_none());
        let script = project_command(root, &["e2e/run.sh", "x"]).expect("a command");
        assert_eq!(script.get_program(), "/the/project/e2e/run.sh");
        assert_eq!(script.get_args().collect::<Vec<_>>(), ["x"]);
        assert_eq!(script.get_current_dir(), Some(root));
        let cargo = project_command(root, &["cargo", "xtask", "sign-in"]).expect("a command");
        assert_eq!(cargo.get_program(), "cargo");
        assert_eq!(cargo.get_args().collect::<Vec<_>>(), ["xtask", "sign-in"]);
    }
}
