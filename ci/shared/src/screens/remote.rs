//! `screens --on <host>`: the pictures taken on another Mac (`m1`) of this
//! working tree, uncommitted changes and all: the tree mirrored to
//! `~/Developer/<repo's folder>` there (what git ignores, `.git` and the
//! secrets left out), the site this Mac's dev loop by its `.local` name
//! unless one is given, the pictures copied back into the app's
//! `target/screens/` every few seconds while they are taken and once at
//! the end. The run there is its exit; a stop here hangs its terminal up.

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

use crate::steps;

/// How often the pictures come back while they are taken.
const EVERY: Duration = Duration::from_secs(5);

/// A picture's own half-made files, never copied back.
const UNFINISHED: [&str; 2] = ["--exclude=*-shot*", "--exclude=*.last"];

/// The pictures taken on `on`: the remote run's exit, or why not.
pub(super) fn screens(
    root: &Path,
    folder: &str,
    on: &str,
    site: &str,
    turn: bool,
) -> Result<u8, String> {
    let name = root
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("the repo's folder has no name")?;
    for (what, text) in [("host", on), ("site", site)] {
        if !text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ":/.-_@".contains(c))
        {
            return Err(format!(
                "the {what} {text} has a character a shell would read"
            ));
        }
    }
    let there = format!("Developer/{name}");
    let pictures = root.join(folder).join("target/screens");

    let mut mirror = steps::command("rsync");
    mirror
        .current_dir(root)
        .args([
            "-az",
            "--delete",
            "--exclude=.git",
            "--exclude=secrets*.env",
            "--exclude=.DS_Store",
            "--filter=:- .gitignore",
            "./",
        ])
        .arg(format!("{on}:{there}/"));
    ran(&mut mirror, "the tree not mirrored")?;
    let mut cleared = steps::command("ssh");
    cleared.args([on, &format!("rm -rf {there}/{folder}/target/screens")]);
    ran(&mut cleared, "the old pictures there not removed")?;
    if pictures.exists() {
        std::fs::remove_dir_all(&pictures)
            .map_err(|error| format!("{}: {error}", pictures.display()))?;
    }
    std::fs::create_dir_all(&pictures)
        .map_err(|error| format!("{}: {error}", pictures.display()))?;
    println!(
        "shared-ci screens: on {on}, the pictures in {}",
        pictures.display()
    );
    steps::quiet("open", &[&pictures.display().to_string()]);

    let from = format!("{on}:{there}/{folder}/target/screens/");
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
        &format!("cd {there} && zsh -lc 'cargo xtask screens{turn} --{site}'"),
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
