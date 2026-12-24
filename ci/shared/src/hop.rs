//! The hop: a job at a revision runs that revision's own xtask, with its
//! own settings and its own pinned shared CI, never the copy that started
//! it. Built once a hash and kept in `target/ci/bin/`, then exec'd in this
//! process's place, so a TERM and the exit code pass straight through.
//! Once a chain: the inner knows itself by its mark.

use std::{
    env,
    ffi::OsString,
    fs::{self, File},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

use anyhow::{Context, Result, bail};

use crate::{
    git,
    lock::{self, Lock},
    steps::{self, Outcome},
};

/// The hop's mark: the full hash the inner was built from.
pub const MARK: &str = "CI_HOPPED";

/// Where this process stands after `to`.
#[derive(Debug, PartialEq, Eq)]
pub enum Hop {
    /// It is the revision's own xtask: the job runs here.
    Here,
    /// A TERM, an INT or a HUP came before the hop: nothing ran.
    Stopped,
}

/// This process made the xtask of the revision `args[1]` names: here
/// where it already is, else exec'd with the same `args`, the revision
/// given as its full hash (a ref moving meanwhile changes nothing), never
/// to return but on an error or a stop.
pub fn to(root: &Path, args: &[OsString]) -> Result<Hop> {
    const AT: usize = 1;
    let revision = args
        .get(AT)
        .and_then(|arg| arg.to_str())
        .context("no revision to hop to")?;
    stoppable(hop(root, args, Some(AT), revision))
}

/// The same, to the xtask of `revision`, one `args` does not name; `args`
/// passed as they are. The inner is at its place whatever `revision` names
/// by now: a main that moved meanwhile refuses nothing.
pub fn to_revision(root: &Path, args: &[OsString], revision: &str) -> Result<Hop> {
    if let Some(mark) = env::var_os(MARK)
        && mark
            .to_str()
            .is_some_and(|mark| git::full_hash(root, mark).is_ok())
    {
        return Ok(Hop::Here);
    }
    stoppable(hop(root, args, None, revision))
}

/// An error while stopped is the stop.
fn stoppable(hopped: Result<Hop>) -> Result<Hop> {
    match hopped {
        Err(_) if steps::stopped() => Ok(Hop::Stopped),
        hopped => hopped,
    }
}

fn hop(root: &Path, args: &[OsString], at: Option<usize>, revision: &str) -> Result<Hop> {
    let full = git::full_hash(root, revision)?;
    if let Some(mark) = env::var_os(MARK) {
        if mark == full.as_str() {
            return Ok(Hop::Here);
        }
        bail!(
            "started by a hop to {}, asked for {}: not run",
            mark.display(),
            full
        );
    }
    let ci = lock::ci_dir(root);
    fs::create_dir_all(&ci).with_context(|| format!("{} not made", ci.display()))?;
    let Some(lock) = Lock::wait(&ci.join("hop.lock"))? else {
        return Ok(Hop::Stopped);
    };
    let binary = ci.join("bin").join(format!("{full}-xtask"));
    if !binary.is_file() {
        let Some(built) = build(root, &ci, &full)? else {
            return Ok(Hop::Stopped);
        };
        keep(&built, &binary)?;
        cleared(&ci);
    }
    drop(lock);
    // A signal from here to the exec is lost: holding it needs sigprocmask,
    // which is `unsafe` (the maintainer's rule: none).
    if steps::stopped() {
        return Ok(Hop::Stopped);
    }
    let mut args = args.to_vec();
    if let Some(at) = at {
        args[at] = full.clone().into();
    }
    let error = Command::new(&binary)
        .args(&args)
        .env(MARK, &full)
        .current_dir(root)
        .exec();
    Err(error).with_context(|| format!("{} did not start", binary.display()))
}

/// The xtask at `full`, built in a worktree and a target of its own (the
/// watcher's plist builds main's in `target/ci/build`, which could relink
/// the binary before it is kept); `None` where the build was stopped.
fn build(root: &Path, ci: &Path, full: &str) -> Result<Option<PathBuf>> {
    let at = ci.join("at");
    git::worktree(root, &at, full)?;
    let target = ci.join("hop");
    let built = steps::run(
        steps::command(cargo())
            .args(["build", "--locked", "--quiet", "--manifest-path"])
            .arg(at.join("xtask/Cargo.toml"))
            .arg("--target-dir")
            .arg(&target)
            .current_dir(root),
        None,
    )?;
    match built {
        Outcome::Exited(status) if status.success() => Ok(Some(target.join("debug/xtask"))),
        Outcome::Stopped => Ok(None),
        outcome => bail!(
            "the xtask at {} did not build (exit {})",
            git::short(root, full).unwrap_or_else(|_| full.to_owned()),
            outcome.code()
        ),
    }
}

/// The built xtask copied to `binary`, whole or not at all.
fn keep(built: &Path, binary: &Path) -> Result<()> {
    let bin = binary.parent().context("target/ci/bin")?;
    fs::create_dir_all(bin).with_context(|| format!("{} not made", bin.display()))?;
    let name = binary.file_name().context("the binary's name")?.display();
    let partial = bin.join(format!(".{name}.{}", std::process::id()));
    // Its time is when it was kept: a copy can carry the build's.
    fs::copy(built, &partial)
        .and_then(|_| File::open(&partial)?.set_modified(SystemTime::now()))
        .and_then(|()| fs::rename(&partial, binary))
        .with_context(|| format!("{} not copied", binary.display()))
}

/// The cargo that ran this xtask, else the one on the PATH.
fn cargo() -> OsString {
    env::var_os("CARGO").unwrap_or_else(|| "cargo".into())
}

/// How long a hash's kept xtask and its runs' files stay.
const KEPT_FOR: Duration = Duration::from_secs(14 * 24 * 60 * 60);

/// What older hashes left in `target/ci` removed, under the hop's lock:
/// their xtasks, their runs' folders and the watcher's outputs of them.
fn cleared(ci: &Path) {
    let old = |path: &Path| {
        let at = |path: &Path| path.metadata().and_then(|meta| meta.modified()).ok();
        // A folder a run still writes in is as new as its newest file.
        let inside = fs::read_dir(path).into_iter().flatten().flatten();
        inside
            .filter_map(|entry| at(&entry.path()))
            .chain(at(path))
            .max()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age > KEPT_FOR)
    };
    for folder in [ci.join("bin"), ci.to_path_buf()] {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if !entry.file_name().to_str().is_some_and(of_a_hash) || !old(&path) {
                continue;
            }
            let _ = if path.is_dir() {
                fs::remove_dir_all(&path)
            } else {
                fs::remove_file(&path)
            };
        }
    }
}

/// Whether a name in `target/ci` is a hash's own: `<hash>-xtask`,
/// `watch-<hash>.txt`, or the hash alone.
fn of_a_hash(name: &str) -> bool {
    let hash = name
        .strip_suffix("-xtask")
        .or_else(|| name.strip_prefix("watch-")?.strip_suffix(".txt"))
        .unwrap_or(name);
    (8..=40).contains(&hash.len()) && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_older_hashes_left_goes_and_nothing_else() {
        let ci = env::temp_dir().join(format!("hop-test-{}", std::process::id()));
        let long_ago = SystemTime::now() - KEPT_FOR - Duration::from_secs(60);
        let made = |name: &str, at: SystemTime| {
            let path = ci.join(name);
            fs::create_dir_all(path.parent().expect("its folder")).expect("folder");
            fs::write(&path, "").expect("file");
            File::open(&path)
                .and_then(|file| file.set_modified(at))
                .expect("its time");
        };
        let now = SystemTime::now();
        made("bin/aaaaaaaa1-xtask", long_ago);
        made("bin/bbbbbbbb1-xtask", now);
        made("watch-aaaaaaaa.txt", long_ago);
        made("watch-tried.txt", long_ago);
        made("run.lock", long_ago);
        made("aaaaaaaa/suite.txt", long_ago);
        made("cccccccc/suite.txt", now);
        for folder in ["aaaaaaaa", "cccccccc"] {
            File::open(ci.join(folder))
                .and_then(|folder| folder.set_modified(long_ago))
                .expect("its time");
        }
        cleared(&ci);
        for (name, there) in [
            ("bin/aaaaaaaa1-xtask", false),
            ("bin/bbbbbbbb1-xtask", true),
            ("watch-aaaaaaaa.txt", false),
            ("watch-tried.txt", true),
            ("run.lock", true),
            ("aaaaaaaa", false),
            ("cccccccc/suite.txt", true),
        ] {
            assert_eq!(ci.join(name).exists(), there, "{name}");
        }
        fs::remove_dir_all(&ci).expect("removed");
    }
}
