//! The hop: a job at a revision runs that revision's own xtask, with its
//! own settings and its own pinned shared CI, never the copy that started
//! it. Built once a hash and kept in `target/ci/bin/`, then exec'd in this
//! process's place, so a TERM and the exit code pass straight through.
//! Once a chain: the inner knows itself by its mark.

use std::{
    env,
    ffi::OsString,
    fs,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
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
/// passed as they are.
pub fn to_revision(root: &Path, args: &[OsString], revision: &str) -> Result<Hop> {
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
    fs::copy(built, &partial)
        .and_then(|_| fs::rename(&partial, binary))
        .with_context(|| format!("{} not copied", binary.display()))
}

/// The cargo that ran this xtask, else the one on the PATH.
fn cargo() -> OsString {
    env::var_os("CARGO").unwrap_or_else(|| "cargo".into())
}
