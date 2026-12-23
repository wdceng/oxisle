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

use crate::{git, steps};

/// How often the pictures come back while they are taken.
const EVERY: Duration = Duration::from_secs(5);

/// A picture's own half-made files, never copied back.
const UNFINISHED: [&str; 2] = ["--exclude=*-shot*", "--exclude=*.last"];

/// The look's exit where the repo there is missing.
const NO_REPO: i32 = 90;

/// The pictures' repo on the other Mac: `Developer/<this repo's folder>`.
fn repo_there(root: &Path) -> Result<String, String> {
    root.file_name()
        .and_then(|name| name.to_str())
        .map(|name| format!("Developer/{name}"))
        .ok_or_else(|| "the repo's folder has no name".to_owned())
}

/// The look there: the repo's presence, then the holders of its locks
/// (the pictures', a run's, each lane's), by `lsof`, since the xtask there
/// is the one of an older hash until the checkout. Each name alone and no
/// glob: lsof gives up on every name where one is missing, and zsh, the
/// login shell, on a glob that matches nothing.
fn look(repo: &str) -> String {
    format!(
        "cd {repo} 2>/dev/null && test -d .git || exit {NO_REPO}; for f in target/e2e/alone/screens.lock target/ci/run.lock; do test -e $f && lsof -t $f; done; test -d target/e2e/running && lsof -t +d target/e2e/running; exit 0"
    )
}

/// Each text checked for a character a shell would read.
fn plain(texts: &[(&str, &str)]) -> Result<(), String> {
    for (what, text) in texts {
        if !steps::plain(text, ":/.-_@") {
            return Err(format!(
                "the {what} {text} has a character a shell would read"
            ));
        }
    }
    Ok(())
}

/// The pictures taken on `on`: the remote run's exit, or why not.
pub(super) fn screens(
    root: &Path,
    folder: &str,
    on: &str,
    site: &str,
    turn: bool,
) -> Result<u8, String> {
    let repo = repo_there(root)?;
    plain(&[
        ("host", on),
        ("site", site),
        ("repo", &repo),
        ("folder", folder),
    ])?;
    let changed = git::git(root, &["status", "--porcelain", "--untracked-files=no"])
        .map_err(|error| format!("git status: {error:#}"))?;
    if !changed.trim().is_empty() {
        return Err(
            "the tree has uncommitted changes: the pictures are of a commit, commit first"
                .to_owned(),
        );
    }
    let hash = git::full_hash(root, "HEAD").map_err(|error| format!("no commit: {error:#}"))?;

    let looked = steps::command("ssh")
        .args([on, &look(&repo)])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("ssh: {error}"))?;
    match looked.status.code() {
        Some(0) => {}
        Some(NO_REPO) => {
            return Err(format!(
                "no repo at {on}:{repo} (made once: ssh {on} git init {repo})"
            ));
        }
        code => {
            return Err(format!(
                "{on} not looked at (ssh exit {}): {}",
                code.map_or_else(|| "by a signal".to_owned(), |code| code.to_string()),
                String::from_utf8_lossy(&looked.stderr).trim()
            ));
        }
    }
    let holders = String::from_utf8_lossy(&looked.stdout);
    let holders: Vec<&str> = holders.split_whitespace().collect();
    if !holders.is_empty() {
        return Err(format!(
            "a run holds a lock in {on}:{repo} (pid {}): start this one after it",
            holders.join(" ")
        ));
    }
    git::git(
        root,
        &[
            "push",
            "-q",
            &format!("{on}:{repo}"),
            &format!("{hash}:refs/screens/{hash}"),
        ],
    )
    .map_err(|error| format!("the hash not pushed to {on}:{repo}: {error:#}"))?;
    // The ref only carries the hash there: gone once it is checked out.
    let mut ready = steps::command("ssh");
    ready.args([
        on,
        &format!(
            "cd {repo} && git checkout -q --force --detach {hash} && git update-ref -d refs/screens/{hash} && rm -rf {folder}/target/screens"
        ),
    ]);
    ran(&mut ready, "the hash not checked out there")?;

    let pictures = root.join(folder).join("target/screens");
    if pictures.exists() {
        std::fs::remove_dir_all(&pictures)
            .map_err(|error| format!("{}: {error}", pictures.display()))?;
    }
    std::fs::create_dir_all(&pictures)
        .map_err(|error| format!("{}: {error}", pictures.display()))?;
    let short = hash.get(..8).unwrap_or(&hash);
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
    let turn = if turn { " --turn" } else { "" };
    let mut run = steps::command("ssh");
    run.args([
        "-tt",
        on,
        &format!("cd {repo} && zsh -lc 'cargo xtask screens{turn} --{site}'"),
    ]);
    let outcome = steps::run(&mut run, None).map_err(|error| format!("ssh: {error:#}"));
    done.store(true, Ordering::Relaxed);
    let _ = copier.join();
    let back = pulled(&from, &pictures);
    let code = match outcome? {
        steps::Outcome::Stopped => 130,
        outcome => outcome.code(),
    };
    if !back {
        eprintln!("shared-ci screens: the last pictures not copied back from {on}");
        return Ok(code.max(1));
    }
    Ok(code)
}

/// The run in the project's repo on `on` stopped: the word's exit there.
pub(super) fn stopped(root: &Path, on: &str) -> Result<u8, String> {
    let repo = repo_there(root)?;
    plain(&[("host", on), ("repo", &repo)])?;
    let mut stop = steps::command("ssh");
    stop.args([
        on,
        &format!("cd {repo} && zsh -lc 'cargo xtask screens --stop'"),
    ]);
    match steps::run(stop.stdin(Stdio::null()), None) {
        Ok(steps::Outcome::Stopped) => Ok(130),
        Ok(outcome) => Ok(outcome.code()),
        Err(error) => Err(format!("ssh: {error:#}")),
    }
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

/// A step that must succeed.
fn ran(command: &mut std::process::Command, why: &str) -> Result<(), String> {
    match steps::run(command.stdin(Stdio::null()), None) {
        Ok(steps::Outcome::Stopped) => Err(crate::lanes::STOPPED.to_owned()),
        Ok(outcome) if outcome.code() == 0 => Ok(()),
        Ok(outcome) => Err(format!("{why} ({})", outcome.code())),
        Err(error) => Err(format!("{why}: {error:#}")),
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, process::Command};

    use super::*;

    /// The look as zsh, the other Mac's login shell, runs it: a held lock
    /// in a folder with no other lock is named by its holder; a repo with
    /// none says nothing; a folder that is no repo is NO_REPO.
    #[test]
    fn the_look_names_a_locks_holder_under_zsh() {
        let at = std::env::temp_dir().join(format!("screens-look-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        let looked = || {
            Command::new("zsh")
                .args(["-c", &look(&at.display().to_string())])
                .output()
                .expect("zsh runs")
        };
        let missing = looked();
        assert_eq!(missing.status.code(), Some(NO_REPO));

        fs::create_dir_all(at.join(".git")).expect("a repo");
        let quiet = looked();
        assert_eq!(quiet.status.code(), Some(0));
        assert!(quiet.stdout.is_empty());

        fs::create_dir_all(at.join("target/e2e/running")).expect("the locks' folder");
        let _held = fs::File::create(at.join("target/e2e/running/a.lock")).expect("a lock");
        let busy = looked();
        assert_eq!(busy.status.code(), Some(0));
        assert!(
            String::from_utf8_lossy(&busy.stdout)
                .split_whitespace()
                .any(|pid| pid == std::process::id().to_string()),
            "{busy:?}"
        );
        fs::remove_dir_all(&at).expect("cleaned");
    }
}
