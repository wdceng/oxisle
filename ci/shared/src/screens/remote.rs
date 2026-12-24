//! `screens --on <host>`: the pictures taken on another Mac (`m1`) of this
//! repo's commit, by its hash, as a run is: the tree must have no
//! uncommitted change; the hash pushed to the pictures' own repo there,
//! `~/Developer/<this repo's folder>` (made once by hand with `git init`,
//! never a run's checkout, so no run's tree is swapped), refused where a
//! run there holds a lock (another pictures run, a run, a lane); checked
//! out there, its pushed ref deleted at once, and the word run against
//! this Mac's dev loop by its `.local` name unless a site is given; the
//! pictures copied back into the app's `target/screens/` every few
//! seconds while they are taken and once at the end. The run there is its
//! exit; a stop here hangs its terminal up. `screens --stop --on <host>`
//! stops the run in that repo.

use std::{
    path::Path,
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use crate::{
    git, running,
    steps::{self, Outcome},
    there::{self, By},
};

/// How often the pictures come back while they are taken.
const EVERY: Duration = Duration::from_secs(5);

/// A picture's own half-made files, never copied back.
const UNFINISHED: [&str; 2] = ["--exclude=*-shot*", "--exclude=*.last"];

/// The ref the pictures' hash is pushed under.
const REF: &str = "screens";

/// The pictures' repo on the other Mac: `Developer/<this repo's folder>`.
fn repo_there(root: &Path) -> Result<String, String> {
    root.file_name()
        .and_then(|name| name.to_str())
        .map(|name| format!("Developer/{name}"))
        .ok_or_else(|| "the repo's folder has no name".to_owned())
}

/// The pictures taken on `on`: the remote run's exit, or why not.
pub(super) fn screens(root: &Path, folder: &str, on: &str, site: &str) -> Result<u8, String> {
    let repo = repo_there(root)?;
    for (what, text) in [
        ("host", on),
        ("site", site),
        ("repo", &repo),
        ("folder", folder),
    ] {
        there::plain(what, text)?;
    }
    let changed = git::git(root, &["status", "--porcelain", "--untracked-files=no"])
        .map_err(|error| format!("git status: {error:#}"))?;
    if !changed.trim().is_empty() {
        return Err(
            "the tree has uncommitted changes: the pictures are of a commit, commit first"
                .to_owned(),
        );
    }
    let hash = git::full_hash(root, "HEAD").map_err(|error| format!("no commit: {error:#}"))?;
    let short = git::short(root, &hash).map_err(|error| format!("{error:#}"))?;

    there::pushed(root, on, &repo, &hash, REF)?;
    let line = format!(
        "{} && rm -rf {folder}/target/screens",
        there::checkout(&repo, &hash, By::Ref(REF), None)
    );
    let ready = steps::run(steps::command("ssh").args([on, &line]), None)
        .map_err(|error| format!("ssh: {error:#}"))?;
    match &ready {
        Outcome::Exited(status) if status.success() => {}
        Outcome::Exited(status) if status.code() == Some(running::BUSY) => {
            return Err(there::busy(on, &repo));
        }
        Outcome::Stopped => return Err(steps::STOPPED.to_owned()),
        other => {
            return Err(format!(
                "the hash not checked out in {on}:{repo} ({})",
                other.code()
            ));
        }
    }

    let pictures = root.join(folder).join("target/screens");
    if pictures.exists() {
        std::fs::remove_dir_all(&pictures)
            .map_err(|error| format!("{}: {error}", pictures.display()))?;
    }
    std::fs::create_dir_all(&pictures)
        .map_err(|error| format!("{}: {error}", pictures.display()))?;
    println!(
        "shared-ci screens: on {on} at {short}, the pictures in {}",
        pictures.display()
    );
    steps::quiet("open", &[&pictures.display().to_string()]);

    let from = format!("{on}:{repo}/{folder}/target/screens/");
    let done = Arc::new(AtomicBool::new(false));
    let copier = {
        let (done, from, pictures) = (Arc::clone(&done), from.clone(), pictures.clone());
        thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                thread::sleep(EVERY);
                let _ = pulled(&from, &pictures);
            }
        })
    };
    let mut run = steps::command("ssh");
    run.args([
        "-tt",
        on,
        &format!("cd {repo} && zsh -lc 'cargo xtask screens --{site}'"),
    ]);
    let outcome = steps::run(&mut run, None).map_err(|error| format!("ssh: {error:#}"));
    done.store(true, Ordering::Relaxed);
    let _ = copier.join();
    let back = pulled(&from, &pictures);
    let code = outcome?.code();
    if !back {
        eprintln!("shared-ci screens: the last pictures not copied back from {on}");
        return Ok(code.max(1));
    }
    Ok(code)
}

/// The run in the project's repo on `on` stopped: the word's exit there.
pub(super) fn stopped(root: &Path, on: &str) -> Result<u8, String> {
    let repo = repo_there(root)?;
    there::plain("host", on)?;
    there::plain("repo", &repo)?;
    let mut stop = steps::command("ssh");
    stop.args([
        on,
        &format!("cd {repo} && zsh -lc 'cargo xtask screens --stop'"),
    ]);
    steps::run(&mut stop, None)
        .map(|outcome| outcome.code())
        .map_err(|error| format!("ssh: {error:#}"))
}

/// The pictures copied back: whether rsync did.
fn pulled(from: &str, pictures: &Path) -> bool {
    steps::command("rsync")
        .arg("-a")
        .args(UNFINISHED)
        .arg(from)
        .arg(pictures)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}
