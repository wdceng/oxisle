//! The throwaway site a run tests or scans, one way for every project: built
//! into `target/e2e`, its own ports, a fresh database and Mailpit a run, the
//! server, both waited for and stopped on every path. The lanes call its
//! words; the scan's site command can be `scan-site`. From the repo's root.
//!
//!   site-build                          the site and the tests, refused beside a run
//!   ports-free <port>…                  each port free, or exit 1
//!   site-seed <lane>                    a fresh database, filled by the seed's commands
//!   site-serve <lane> <smtp> <web>      Mailpit and the server, until a TERM
//!   site-up <lane> <site> [<driver>]    the site and the driver up within a minute
//!   scan-site                           the scan's site, held, built, seeded, served

use std::{
    env,
    ffi::OsString,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process};

use crate::{
    Scan, Settings, Site, git,
    lanes::last_lines,
    nextest, running, scan,
    steps::{self, STOPPED},
    words,
};

/// The build's folder, from the root.
pub const TARGET: &str = "target/e2e";
/// The scan's files and log, from the root.
pub(crate) const SCAN_LANE: &str = "target/security";
/// How long the site and the driver may take to answer.
const UP_WITHIN: Duration = Duration::from_secs(60);

/// What the build, the server and a lane's tests read, set on every
/// command run here.
pub fn dressed(mut command: Command) -> Command {
    command
        .env("CARGO_TARGET_DIR", TARGET)
        .env("LEPTOS_SITE_ROOT", format!("{TARGET}/site"))
        .env("LOCO_ENV", "e2e");
    command
}

/// The server's binary.
fn server(root: &Path, site: &Site) -> Command {
    let mut command = steps::command(root.join(TARGET).join("debug").join(site.binary));
    command.current_dir(root);
    dressed(command)
}

/// The site and the tests, built unless E2E_BUILT=1: never beside a running
/// lane or scan (a build rewrites the files they serve), `own` left out of
/// the runs beside.
pub fn build(root: &Path, site: &Site, own: &[String]) -> Result<(), String> {
    if env::var_os("E2E_BUILT").is_some_and(|built| !built.is_empty()) {
        return Ok(());
    }
    let mut held = running::held_here();
    held.extend_from_slice(own);
    let others = running::running(root, &held);
    if !others.is_empty() {
        return Err(running::refusal(&others));
    }
    for step in site.build {
        let command = steps::project_command(root, step).ok_or("an empty build step")?;
        let named = step.join(" ");
        match steps::run(&mut dressed(command), None) {
            Ok(steps::Outcome::Exited(status)) if status.success() => {}
            Ok(steps::Outcome::Exited(status)) => return Err(format!("{named} failed ({status})")),
            Ok(_) => return Err(STOPPED.to_owned()),
            Err(error) => return Err(format!("{named} did not start: {error:#}")),
        }
    }
    Ok(())
}

/// Whether something listens on `port`, on any address.
pub fn port_taken(port: u16) -> bool {
    steps::command("lsof")
        .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-t"])
        .output()
        .is_ok_and(|out| !out.stdout.is_empty())
}

/// Every port given free, or the first taken named.
pub fn ports_free(ports: &[u16]) -> Result<(), String> {
    match ports.iter().find(|&&port| port_taken(port)) {
        Some(port) => Err(format!(
            "port {port} is taken: a run still going, or something else on it"
        )),
        None => Ok(()),
    }
}

/// The run's database fresh in `lane`, then the seed's commands, their
/// output in `seed.log`.
pub fn seed(
    root: &Path,
    site: &Site,
    lane: &Path,
    env: &[(&str, String)],
) -> Result<Vec<(String, String)>, String> {
    fs::create_dir_all(lane).map_err(|error| format!("{}: {error}", lane.display()))?;
    for end in ["", "-wal", "-shm", "-journal"] {
        let _ = fs::remove_file(lane.join(format!("{}{end}", site.database)));
    }
    let _ = fs::remove_file(lane.join(SEEDED));
    let log_path = lane.join("seed.log");
    let log =
        File::create(&log_path).map_err(|error| format!("{}: {error}", log_path.display()))?;
    for args in site.seed {
        let out = log.try_clone().map_err(|error| error.to_string())?;
        let err = log.try_clone().map_err(|error| error.to_string())?;
        let mut command = server(root, site);
        command
            .args(*args)
            .envs(env.iter().map(|(key, value)| (*key, value.as_str())))
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err);
        if !matches!(steps::run(&mut command, None), Ok(steps::Outcome::Exited(status)) if status.success())
        {
            return Err(format!(
                "seeding the database failed; {}:\n{}",
                log_path.display(),
                last_lines(&nextest::read(&log_path), 20)
            ));
        }
    }
    seeded(lane)
}

/// The lane's own values the project's seed may write, `KEY=VALUE` a line
/// (a sign-in link, a key), given to the server and the tests.
const SEEDED: &str = "lane.env";

/// The seed's `KEY=VALUE` lines in `lane`, none where it wrote no file.
pub fn seeded(lane: &Path) -> Result<Vec<(String, String)>, String> {
    let path = lane.join(SEEDED);
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(Vec::new());
    };
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            line.split_once('=')
                .filter(|(key, _)| !key.is_empty())
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .ok_or_else(|| format!("{}: not KEY=VALUE: {line}", path.display()))
        })
        .collect()
}

/// Mailpit and the server for `lane`, until a TERM, an INT or a HUP: then
/// both resumed (a server a test left paused would hold the signal),
/// stopped and waited for. The server's process id in `server.pid`; a
/// database of Mailpit's own, fresh each run.
fn serve(
    root: &Path,
    site: &Site,
    lane: &Path,
    (smtp, web): (u16, u16),
    env: &[(&str, String)],
) -> Result<(), String> {
    fs::create_dir_all(lane).map_err(|error| format!("{}: {error}", lane.display()))?;
    for old in ["mailpit.db", "mailpit.db-wal", "mailpit.db-shm"] {
        let _ = fs::remove_file(lane.join(old));
    }
    let mailpit = steps::command("mailpit")
        .arg("--database")
        .arg(lane.join("mailpit.db"))
        .args(["--smtp", &format!("127.0.0.1:{smtp}")])
        .args(["--listen", &format!("127.0.0.1:{web}")])
        .arg("--quiet")
        .stdin(Stdio::null())
        .spawn()
        .map_err(|error| format!("mailpit did not start: {error}"))?;
    let mut started = Started(vec![mailpit]);
    let log_path = lane.join("server.log");
    let log =
        File::create(&log_path).map_err(|error| format!("{}: {error}", log_path.display()))?;
    let err = log.try_clone().map_err(|error| error.to_string())?;
    let seeded = seeded(lane)?;
    let server = server(root, site)
        .arg("start")
        .envs(env.iter().map(|(key, value)| (*key, value.as_str())))
        .envs(seeded.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(err)
        .spawn()
        .map_err(|error| format!("{} start did not start: {error}", site.binary))?;
    let server_id = server.id();
    started.0.push(server);
    let pid_path = lane.join("server.pid");
    fs::write(&pid_path, format!("{server_id}\n"))
        .map_err(|error| format!("{}: {error}", pid_path.display()))?;
    while !steps::stopped() {
        for child in &mut started.0 {
            if let Ok(Some(status)) = child.try_wait() {
                return Err(format!("the site ended ({status}); {}", log_path.display()));
            }
        }
        thread::sleep(steps::TICK);
    }
    Ok(())
}

/// What `serve` started, stopped and waited for however it ends.
struct Started(Vec<Child>);

impl Drop for Started {
    fn drop(&mut self) {
        for child in &mut self.0 {
            if let Some(pid) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
                let _ = kill_process(pid, Signal::CONT);
                let _ = kill_process(pid, Signal::TERM);
            }
        }
        // Killed where one is deaf to its TERM.
        for child in &mut self.0 {
            let _ = steps::stop(child);
        }
    }
}

/// Whether the site at `address` answers `path` with a success.
pub(crate) fn answers(address: &str, path: &str) -> bool {
    scan::answer(&[], &format!("{address}{path}")).starts_with('2')
}

/// This Mac's `port`, as `answers` asks it.
fn local(port: u16) -> String {
    format!("http://localhost:{port}")
}

/// The site and the driver, where the run has one, up within a minute, or
/// their last words.
pub fn up(lane: &Path, health: &str, site: u16, driver: Option<u16>) -> Result<(), String> {
    up_within(lane, health, site, driver, UP_WITHIN)
}

/// `up` within `limit`.
fn up_within(
    lane: &Path,
    health: &str,
    site: u16,
    driver: Option<u16>,
    limit: Duration,
) -> Result<(), String> {
    let started = Instant::now();
    loop {
        if answers(&local(site), health)
            && driver.is_none_or(|port| answers(&local(port), "/status"))
        {
            return Ok(());
        }
        if steps::stopped() {
            return Err(STOPPED.to_owned());
        }
        if started.elapsed() >= limit {
            let tail = |name: &str| {
                let path = lane.join(name);
                let text = nextest::read(&path);
                format!("==> {} <==\n{}", path.display(), last_lines(&text, 20))
            };
            return Err(format!(
                "the site or the driver did not start within a minute:\n{}\n{}",
                tail("server.log"),
                tail("driver.log")
            ));
        }
        thread::sleep(Duration::from_secs(1));
    }
}

/// The scan's site: held as `scan`, built unless E2E_BUILT=1, seeded and
/// served on the scan's ports, its files and log in `target/security/`,
/// until the scan's TERM. The scan gives E2E_BINDING, RUST_LOG and the
/// raised rate variables, and checks its own port.
fn scan_site(root: &Path, site: &Site, scan: &Scan) -> Result<(), String> {
    let _held = running::take(root, "scan", std::process::id())?;
    let lane = root.join(SCAN_LANE);
    ports_free(&[scan.mail.0, scan.mail.1])?;
    build(root, site, &["scan".to_owned()])?;
    let env = [
        ("E2E_PORT", scan.port.to_string()),
        ("E2E_SMTP_PORT", scan.mail.0.to_string()),
        ("E2E_LANE_DIR", SCAN_LANE.to_owned()),
    ];
    seed(root, site, &lane, &env)?;
    serve(root, site, &lane, scan.mail, &env)
}

/// A word's ending: `words::ended`, a site served until its stop 130 too.
fn ended(made: Result<(), String>, word: &str) -> u8 {
    words::ended(word, made.map(|()| if steps::stopped() { 130 } else { 0 }))
}

/// The site's words; `None` where the word is none of these.
pub fn word(settings: &Settings, args: &[OsString]) -> Option<u8> {
    let texts = words::texts(args).unwrap_or_default();
    let (&name, rest) = texts.split_first()?;
    if !matches!(
        name,
        "site-build" | "ports-free" | "site-seed" | "site-serve" | "site-up" | "scan-site"
    ) {
        return None;
    }
    let usage = |line: &str| {
        eprintln!("usage: cargo xtask {line}");
        Some(2)
    };
    let port = |text: &str| text.parse::<u16>().ok();
    if name == "ports-free" {
        let ports: Option<Vec<u16>> = rest.iter().map(|text| port(text)).collect();
        return match ports {
            Some(ports) if !ports.is_empty() => Some(ended(ports_free(&ports), name)),
            _ => usage("ports-free <port>…"),
        };
    }
    let root = match git::root_for(name) {
        Ok(root) => root,
        Err(code) => return Some(code),
    };
    let Some(site) = settings.site else {
        return Some(words::missing(name, "site", "site"));
    };
    let lane = |text: &str| -> PathBuf { root.join(text) };
    Some(match (name, rest) {
        ("site-build", []) => ended(build(&root, &site, &[]), name),
        ("site-seed", [at]) => ended(seed(&root, &site, &lane(at), &[]).map(drop), name),
        ("site-serve", [at, smtp, web]) => match (port(smtp), port(web)) {
            (Some(smtp), Some(web)) => {
                ended(serve(&root, &site, &lane(at), (smtp, web), &[]), name)
            }
            _ => return usage("site-serve <lane> <smtp> <web>"),
        },
        ("site-up", [at, port_text, rest @ ..]) if rest.len() <= 1 => {
            match (port(port_text), rest.first().map(|text| port(text))) {
                (Some(site_port), None) => ended(up(&lane(at), site.health, site_port, None), name),
                (Some(site_port), Some(Some(driver))) => {
                    ended(up(&lane(at), site.health, site_port, Some(driver)), name)
                }
                _ => return usage("site-up <lane> <site> [<driver>]"),
            }
        }
        ("scan-site", []) => match &settings.scan {
            Some(scan) => ended(scan_site(&root, &site, scan), name),
            None => words::missing(name, "scan", "scan"),
        },
        ("site-build", _) => return usage("site-build"),
        ("site-seed", _) => return usage("site-seed <lane>"),
        ("site-serve", _) => return usage("site-serve <lane> <smtp> <web>"),
        ("site-up", _) => return usage("site-up <lane> <site> [<driver>]"),
        _ => return usage("scan-site"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A site that never answers is red with both logs' last lines.
    #[test]
    fn a_site_that_never_answers_is_said_with_its_logs() {
        let at = std::env::temp_dir().join(format!("site-never-up-{}", std::process::id()));
        fs::create_dir_all(&at).expect("made");
        fs::write(at.join("server.log"), "the server's last words\n").expect("written");
        fs::write(at.join("driver.log"), "the driver's last words\n").expect("written");
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .expect("a free port")
            .port();
        let why = up_within(&at, "/up", port, None, Duration::ZERO).expect_err("no site there");
        for said in [
            "did not start within a minute",
            "server.log <==\nthe server's last words",
            "driver.log <==\nthe driver's last words",
        ] {
            assert!(why.contains(said), "{why}");
        }
        fs::remove_dir_all(&at).expect("cleaned");
    }

    #[test]
    fn the_seeds_values_are_read_a_line_each() {
        let at = std::env::temp_dir().join(format!("seeded-{}", std::process::id()));
        fs::create_dir_all(&at).expect("made");
        assert_eq!(seeded(&at), Ok(Vec::new()));
        let path = at.join(SEEDED);
        fs::write(
            &path,
            "# made by the seed\nE2E_ADMIN_LINK=http://x/a?t=1=2\n\nE2E_PUSH_KEY=k\n",
        )
        .expect("written");
        assert_eq!(
            seeded(&at),
            Ok(vec![
                ("E2E_ADMIN_LINK".to_owned(), "http://x/a?t=1=2".to_owned()),
                ("E2E_PUSH_KEY".to_owned(), "k".to_owned()),
            ])
        );
        fs::write(&path, "no value here\n").expect("written");
        assert!(seeded(&at).is_err());
        let _ = fs::remove_dir_all(&at);
    }

    #[test]
    fn a_port_something_listens_on_is_named() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("its port").port();
        assert_eq!(
            ports_free(&[port]),
            Err(format!(
                "port {port} is taken: a run still going, or something else on it"
            ))
        );
        drop(listener);
        assert_eq!(ports_free(&[port]), Ok(()));
    }
}
