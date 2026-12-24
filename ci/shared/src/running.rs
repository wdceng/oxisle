//! The lanes and the scan running in a repo, one lock a run: its name's
//! file in `target/e2e/running/`, locked while the run lives (freed by the
//! kernel however the run ends), the run's process id written in it. In
//! place of reading the other runs' command lines (`pgrep`, `lsof`).
//!
//!   lane-hold <name> <pid>   holds <name> while <pid> lives; says `held`
//!   lanes-running            the names held, one a line, but E2E_HELD's
//!   lanes-running --mac      every repo's runs on this Mac, from the
//!                            twins of their locks in the user's caches

use std::{
    env,
    fs::{self, File, OpenOptions, TryLockError},
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use rustix::process::{Pid, test_kill_process};

use crate::{git, lanes::STOPPED, steps, words};

/// Where the locks are, from the repo's root.
const FOLDER: &str = "target/e2e/running";
/// This Mac's list of every repo's runs, under the user's home.
const MAC_FOLDER: &str = "Library/Caches/shared-ci/running";
/// Where a word's own one-a-repo lock is, which no lane counts.
const ALONE: &str = "target/e2e/alone";
/// How often a holder asks whether its run still lives.
const POLL: Duration = Duration::from_millis(200);
/// How long a take waits for a lock its ended run has not yet let go.
const LETTING_GO: Duration = Duration::from_secs(2);

/// The exit of `free_there` where a run holds a lock.
pub(crate) const BUSY: i32 = 91;
/// A shell line that prints the holders of a repo's locks, from its root:
/// the pictures', a run's, each lane's, by `lsof`, since the xtask there is
/// an older hash's until the checkout. Each name alone and no glob: lsof
/// gives up on every name where one is missing, and zsh, the login shell,
/// on a glob that matches nothing.
const HOLDERS: &str = "for f in target/e2e/alone/screens.lock target/ci/run.lock; do test -e $f && lsof -t $f; done; test -d target/e2e/running && lsof -t +d target/e2e/running";
/// The commit a word started from another Mac is for (`still_at`).
const AT: &str = "E2E_AT";

/// A shell command that ends its shell with `BUSY` where a run holds a lock
/// in the repo it stands in: the look before a checkout there.
pub(crate) fn free_there() -> String {
    format!(
        "{{ held=$({{ {HOLDERS}; }} | tr '\\n' ' '); [ -z \"$held\" ] || {{ echo \"held by pid $held\" >&2; exit {BUSY}; }}; }}"
    )
}

/// `line`, a word's shell line there, given the commit it is for.
pub(crate) fn at(hash: &str, line: &str) -> String {
    format!("{AT}={hash} {line}")
}

/// Refused where E2E_AT names a commit other than the one checked out: a
/// run swapped the tree between the checkout there and this word's start.
/// Asked once this word holds its name, which keeps a run off the tree.
pub(crate) fn still_at(root: &Path) -> Result<(), String> {
    let wanted = env::var(AT).unwrap_or_default().to_ascii_lowercase();
    if wanted.is_empty() {
        return Ok(());
    }
    let head = git::full_hash(root, "HEAD").map_err(|error| format!("{error:#}"))?;
    if head.starts_with(&wanted) {
        return Ok(());
    }
    Err(format!(
        "the checkout is at {}, not at {wanted} ({AT}): start it again",
        head.get(..8).unwrap_or(&head)
    ))
}

/// What works on the repo's tree now: its lanes, bars and scan, and the
/// pictures.
pub(crate) fn on_the_tree(root: &Path) -> Vec<String> {
    let mut names = running(root, &[]);
    names.extend(alone_holder(root, "screens").map(|_| "screens".to_owned()));
    names
}

/// The end of all that works on the repo's tree waited for, said once: a
/// run swaps the tree under none of it. `STOPPED` on a stop.
pub(crate) fn none_left(root: &Path) -> Result<(), String> {
    wait_for(
        "the checkout",
        std::process::id(),
        || {
            let names = on_the_tree(root);
            if names.is_empty() {
                Ok(())
            } else {
                Err(Refused::Held(names.join(" ")))
            }
        },
        |names| eprintln!("waiting for {names}, running in this checkout"),
    )
}

/// What a run says when another holds the build or its name.
pub fn refusal(names: &[String]) -> String {
    format!(
        "a lane or the scan is running in this repo ({}): start this one with E2E_BUILT=1 on the same build, or after it",
        names.join(" ")
    )
}

fn lock_file(root: &Path, at: &str, name: &str) -> Result<File, String> {
    let folder = root.join(at);
    fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let path = folder.join(format!("{name}.lock"));
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn pid_of(raw: i32) -> Option<Pid> {
    Pid::from_raw(raw)
}

/// What the lock file says (its holder's id, then its words) where the
/// process it names still lives; none where it has ended. A file naming
/// none is taken as living (a holder between its lock and its write).
fn living_holder(file: &mut File) -> Option<String> {
    let mut said = String::new();
    if file.read_to_string(&mut said).is_err() {
        return Some(String::new());
    }
    let first = said.lines().next().unwrap_or_default();
    match first.trim().parse::<i32>().ok().and_then(pid_of) {
        Some(pid) if test_kill_process(pid).is_err() => None,
        _ => Some(said),
    }
}

/// The names of the runs holding their lock now, in order, but `held`:
/// this run's own and those of the runs that started it (E2E_HELD).
pub fn running(root: &Path, held: &[String]) -> Vec<String> {
    let Ok(entries) = fs::read_dir(root.join(FOLDER)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let path: PathBuf = entry.path();
            let name = path
                .file_name()?
                .to_str()?
                .strip_suffix(".lock")?
                .to_owned();
            if held.contains(&name) {
                return None;
            }
            let mut file = File::open(&path).ok()?;
            match file.try_lock() {
                Err(TryLockError::WouldBlock) if living_holder(&mut file).is_some() => Some(name),
                _ => None,
            }
        })
        .collect();
    names.sort();
    names
}

/// The names this run and the runs that started it hold (E2E_HELD).
pub fn held_here() -> Vec<String> {
    std::env::var("E2E_HELD")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// Why a lock was not taken.
#[derive(Debug)]
pub(crate) enum Refused {
    /// Another living run holds it: what its file says.
    Held(String),
    /// The lock file could not be made, locked or written.
    Failed(String),
}

/// `name`'s lock taken for the run `pid`, its id written in it, or the
/// refusal where another living run holds it. Its twin on this Mac's
/// list is taken too, where it can be: a list that cannot be written
/// never stops a lane.
pub fn take(root: &Path, name: &str, pid: u32) -> Result<Held, String> {
    let repo = take_in(root, FOLDER, name, pid, "").map_err(|refused| match refused {
        Refused::Held(_) => refusal(&[name.to_owned()]),
        Refused::Failed(error) => error,
    })?;
    let mac = mac_folder().ok().and_then(|folder| {
        take_in(
            &folder,
            "",
            &twin_name(root, name),
            pid,
            &twin_words(root, name),
        )
        .ok()
    });
    Ok(Held {
        _repo: repo,
        _mac: mac,
    })
}

/// A run's lock in its repo and its twin on this Mac's list, let go when
/// dropped.
#[derive(Debug)]
#[must_use = "the name is held only while this is"]
pub struct Held {
    _repo: File,
    _mac: Option<File>,
}

/// A twin's file name: the repo's path made a file's, with a hash of the
/// whole path, so two paths the slug makes one (`my_app`, `my-app`) stay
/// two.
fn twin_name(root: &Path, name: &str) -> String {
    let path = root.display().to_string();
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    format!(
        "{}-{:016x}--{name}",
        crate::lanes::slug(&path),
        hasher.finish()
    )
}

/// What a twin says after its run's id: its repo and its name, on one line.
fn twin_words(root: &Path, name: &str) -> String {
    format!("{} {name}", root.display()).replace('\n', " ")
}

/// This Mac's list of the runs of every repo: SHARED_CI_RUNNING_DIR, for
/// the tests, else under the user's home beside the devices' claims; each of
/// this crate's own tests, a folder of its own.
fn mac_folder() -> Result<PathBuf, String> {
    if cfg!(test) {
        return Ok(env::temp_dir().join(format!(
            "shared-ci-mac-runs-{}-{:?}",
            std::process::id(),
            thread::current().id()
        )));
    }
    crate::lanes::cache_folder(MAC_FOLDER, "SHARED_CI_RUNNING_DIR")
}

/// The runs of every repo on this Mac holding their lock now, each as
/// `<repo> <name> (pid N)`, in order.
pub fn on_this_mac() -> Vec<String> {
    let Ok(entries) = mac_folder().and_then(|folder| {
        fs::read_dir(&folder).map_err(|error| format!("{}: {error}", folder.display()))
    }) else {
        return Vec::new();
    };
    let mut runs: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|end| end == "lock"))
        .filter_map(|entry| {
            let mut file = File::open(entry.path()).ok()?;
            match file.try_lock() {
                Err(TryLockError::WouldBlock) => {
                    let said = living_holder(&mut file)?;
                    let mut lines = said.lines();
                    let pid = lines.next()?.trim().to_owned();
                    let words = lines.next()?.trim().to_owned();
                    Some(format!("{words} (pid {pid})"))
                }
                _ => None,
            }
        })
        .collect();
    runs.sort();
    runs
}

/// The word `name`'s own lock taken for the run `pid`, one run of it a
/// repo, in `target/e2e/alone/`, where no lane or site build looks.
pub(crate) fn take_alone(root: &Path, name: &str, pid: u32) -> Result<File, String> {
    take_in(root, ALONE, name, pid, "").map_err(|refused| match refused {
        Refused::Held(_) => {
            format!("another {name} is running in this repo: start this one after it")
        }
        Refused::Failed(error) => error,
    })
}

/// The process id of the living run holding the word `name`'s own lock in
/// this repo; none where no run holds it. A holder between its lock and
/// its id's write is waited for, as long as a take waits.
pub(crate) fn alone_holder(root: &Path, name: &str) -> Option<u32> {
    let mut file = File::open(root.join(ALONE).join(format!("{name}.lock"))).ok()?;
    let deadline = Instant::now() + LETTING_GO;
    loop {
        if !matches!(file.try_lock(), Err(TryLockError::WouldBlock)) {
            return None;
        }
        // A held lock is a living run: an old run's id is the gap too.
        if let Some(pid) = living_holder(&mut file)
            .and_then(|said| said.lines().next().and_then(|pid| pid.trim().parse().ok()))
        {
            return Some(pid);
        }
        if Instant::now() >= deadline {
            return None;
        }
        let _ = file.rewind();
        thread::sleep(Duration::from_millis(20));
    }
}

/// `name`'s lock in the folder `at` under `root` taken for the run `pid`,
/// `holder`'s words written after its id; else held, with what the living
/// holder's file says, or failed.
pub(crate) fn take_in(
    root: &Path,
    at: &str,
    name: &str,
    pid: u32,
    holder: &str,
) -> Result<File, Refused> {
    let mut file = lock_file(root, at, name).map_err(Refused::Failed)?;
    let path = root.join(at).join(format!("{name}.lock"));
    let failed = |error: std::io::Error| Refused::Failed(format!("{}: {error}", path.display()));
    let deadline = Instant::now() + LETTING_GO;
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) => {
                match living_holder(&mut file) {
                    Some(said) => return Err(Refused::Held(said)),
                    None if Instant::now() >= deadline => return Err(Refused::Held(String::new())),
                    None => {}
                }
                let _ = file.rewind();
                thread::sleep(Duration::from_millis(20));
            }
            Err(TryLockError::Error(error)) => return Err(failed(error)),
        }
    }
    let said = if holder.is_empty() {
        format!("{pid}\n")
    } else {
        format!("{pid}\n{holder}\n")
    };
    file.set_len(0)
        .and_then(|()| file.rewind())
        .and_then(|()| file.write_all(said.as_bytes()))
        .and_then(|()| file.flush())
        .map_err(failed)?;
    Ok(file)
}

/// `name`'s lock waited for and taken for the run `pid`, one turn at a
/// time; `STOPPED` where a stop comes first, a refusal where `pid` is gone.
pub fn turn(root: &Path, name: &str, pid: u32) -> Result<File, String> {
    turn_in(root, FOLDER, name, pid, "", |_| {})
}

/// `turn` in the folder `at` under `root`, `holder`'s words written after
/// the id; `waiting` told once what the holder's file says; a lock that
/// cannot be made or written refused at once.
pub(crate) fn turn_in(
    root: &Path,
    at: &str,
    name: &str,
    pid: u32,
    holder: &str,
    waiting: impl FnOnce(&str),
) -> Result<File, String> {
    wait_for(name, pid, || take_in(root, at, name, pid, holder), waiting)
}

/// `take` tried until it takes, for the run `pid` holding `name`: the one
/// wait for a lock; `waiting` told once what the holder's file says,
/// `STOPPED` where a stop comes first, a refusal where `pid` is gone, a
/// failure refused at once.
pub(crate) fn wait_for<T>(
    name: &str,
    pid: u32,
    mut take: impl FnMut() -> Result<T, Refused>,
    waiting: impl FnOnce(&str),
) -> Result<T, String> {
    let gone = || format!("no process {pid} to hold {name} for");
    let process = i32::try_from(pid).ok().and_then(pid_of).ok_or_else(gone)?;
    let mut waiting = Some(waiting);
    loop {
        match take() {
            Ok(lock) => return Ok(lock),
            Err(Refused::Failed(error)) => return Err(error),
            Err(Refused::Held(_)) if steps::stopped() => return Err(STOPPED.to_owned()),
            Err(Refused::Held(_)) if test_kill_process(process).is_err() => return Err(gone()),
            Err(Refused::Held(said)) => {
                if let Some(waiting) = waiting.take() {
                    waiting(&said);
                }
                thread::sleep(POLL);
            }
        }
    }
}

/// The word `lanes-running`: the names, one a line.
pub fn running_word(args: &[std::ffi::OsString]) -> u8 {
    match words::texts(args).as_deref() {
        Some([_]) => {}
        Some([_, "--mac"]) => {
            for run in on_this_mac() {
                println!("{run}");
            }
            return 0;
        }
        _ => {
            eprintln!("usage: cargo xtask lanes-running [--mac]");
            return 2;
        }
    }
    let root = match git::root_for("lanes-running") {
        Ok(root) => root,
        Err(code) => return code,
    };
    for name in running(&root, &held_here()) {
        println!("{name}");
    }
    0
}

/// The words `lane-hold <name> <pid>` and `lane-turn <name> <pid>`: the
/// lock taken, `held` said, kept until the process `pid` is gone. Where
/// another holds it, `lane-hold` refuses, exit 1, its refusal on standard
/// output, the one line its caller reads; `lane-turn` waits its turn (one
/// app build at a time), 130 where stopped first, 1 where `pid` is gone.
pub fn hold_word(args: &[std::ffi::OsString]) -> u8 {
    let Some(&[word, name, raw]) = words::texts(args).as_deref() else {
        eprintln!("usage: cargo xtask lane-hold|lane-turn <name> <pid>");
        return 2;
    };
    let Some((pid, number)) = raw
        .parse::<u32>()
        .ok()
        .and_then(|number| Some((pid_of(i32::try_from(number).ok()?)?, number)))
    else {
        eprintln!("shared-ci {word}: {raw} is no process id");
        return 2;
    };
    let root = match git::root_for(word) {
        Ok(root) => root,
        Err(code) => return code,
    };
    if steps::watch_signals().is_err() {
        return 1;
    }
    let held = if word == "lane-hold" {
        take(&root, name, number).map_err(|said| {
            println!("{said}");
            1
        })
    } else {
        turn(&root, name, number)
            .map(|file| Held {
                _repo: file,
                _mac: None,
            })
            .map_err(|said| words::ended(word, Err(said)))
    };
    let _lock = match held {
        Ok(lock) => lock,
        Err(code) => return code,
    };
    let mut out = std::io::stdout();
    if writeln!(out, "held").and_then(|()| out.flush()).is_err() {
        return 1;
    }
    while test_kill_process(pid).is_ok() && !steps::stopped() {
        thread::sleep(POLL);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("shared-ci-running-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("a root");
        root
    }

    /// The test's root gone, and its Mac's list.
    fn cleaned(root: &Path) {
        fs::remove_dir_all(root).expect("cleaned");
        let _ = fs::remove_dir_all(mac_folder().expect("the Mac's folder"));
    }

    /// A lock held is a run, one let go is none, and this run's own names
    /// are left out.
    #[test]
    fn the_runs_holding_their_locks_are_read_back_whole() {
        let root = root("running");
        let me = std::process::id();
        let firefox = take(&root, "firefox", me).expect("firefox");
        let _app = take(&root, "app-android-37", me).expect("the app's");
        drop(take(&root, "scan", me).expect("the scan, let go"));
        assert_eq!(running(&root, &[]), ["app-android-37", "firefox"]);
        assert_eq!(running(&root, &["firefox".to_owned()]), ["app-android-37"]);
        drop(firefox);
        assert_eq!(running(&root, &[]), ["app-android-37"]);
        cleaned(&root);
    }

    #[test]
    fn a_name_held_is_refused() {
        let root = root("taken");
        let _held = take(&root, "firefox", std::process::id()).expect("firefox");
        let said = take(&root, "firefox", std::process::id()).expect_err("refused");
        assert!(
            said.starts_with("a lane or the scan is running in this repo (firefox)"),
            "{said}"
        );
        cleaned(&root);
    }

    /// A lock that cannot be made is refused at once, never waited for.
    #[test]
    fn a_turn_whose_lock_cannot_be_made_is_refused_at_once() {
        let root = root("failed");
        let blocked = root.join("file");
        fs::write(&blocked, "").expect("a file in the folder's place");
        let said = turn_in(&root, "file", "a", std::process::id(), "", |_| {
            panic!("waited")
        })
        .expect_err("refused");
        assert!(said.starts_with(&blocked.display().to_string()), "{said}");
        fs::remove_dir_all(&root).expect("cleaned");
    }

    /// A lock still held for a run that has ended is no run, and is taken
    /// once its holder lets go.
    #[test]
    fn a_lock_whose_run_ended_is_none_and_is_taken_once_let_go() {
        let root = root("ended");
        // A process id no process has.
        let gone = u32::try_from(i32::MAX).expect("a pid");
        let left = take(&root, "high", gone).expect("high");
        assert!(running(&root, &[]).is_empty(), "an ended run is running");
        let letting_go = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            drop(left);
        });
        let _again = take(&root, "high", std::process::id()).expect("taken once let go");
        letting_go.join().expect("let go");
        cleaned(&root);
    }

    /// Each lock's twin is on this Mac's list, two paths the slug makes one
    /// apart; a twin whose run ended, or one let go, is not.
    #[test]
    fn every_repos_runs_are_listed_by_their_twins() {
        let mac = mac_folder().expect("the Mac's folder");
        let _ = fs::remove_dir_all(&mac);
        let (one, two) = (root("my_app"), root("my-app"));
        assert_ne!(twin_name(&one, "firefox"), twin_name(&two, "firefox"));
        let me = std::process::id();
        let _one = take(&one, "firefox", me).expect("one's");
        let _two = take(&two, "firefox", me).expect("two's");
        drop(take(&one, "scan", me).expect("the scan, let go"));
        let ended = take_in(
            &mac,
            "",
            "ended--high",
            i32::MAX.unsigned_abs(),
            "/gone high",
        )
        .expect("a twin of an ended run");
        let mut listed = vec![
            format!("{} firefox (pid {me})", one.display()),
            format!("{} firefox (pid {me})", two.display()),
        ];
        listed.sort();
        assert_eq!(on_this_mac(), listed);
        drop(ended);
        cleaned(&one);
        cleaned(&two);
    }
}
