//! `push <branch> --lane <filter>`: a task's branch pushed with its tip's
//! lane note, so a browser change's run has its filter from its start. The
//! remote's lane notes fetched first, the note written on the tip (`none`
//! for no lane), then the branch and `refs/notes/ci-lane` pushed together
//! (atomic) to the remote, and to the run origin where the settings have
//! one, its notes made the remote's. Exits 1
//! where a push failed, 2 on a wrong call, 130 stopped before it pushed.
//! One push a repo at a time, the next waiting.

use std::ffi::OsString;

use anyhow::Result;

use crate::{
    Settings,
    git::{self, git},
    lock::Lock,
    notes::{self, LANES as NOTES},
    words,
};

const USAGE: &str = "usage: cargo xtask push <task branch> --lane <part of a test's name|none>, from the project's repo";

/// The word `push`.
pub fn push(settings: &Settings, args: &[OsString]) -> Result<u8> {
    let Some(&[_, branch, "--lane", filter]) = words::texts(args).as_deref() else {
        eprintln!("{USAGE}");
        return Ok(2);
    };
    if !git::is_task_branch(branch) || !notes::is_filter(filter) {
        eprintln!("{USAGE}");
        return Ok(2);
    }
    let root = match git::root_for("push") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    let Ok(full) = git::full_hash(&root, &format!("refs/heads/{branch}")) else {
        eprintln!("shared-ci push: no branch {branch} here");
        return Ok(2);
    };
    let short = git::short(&root, &full)?;
    let mut remotes = vec![settings.remote];
    remotes.extend(settings.run_origin);
    // One push a repo at a time, from the notes' fetch to the last push:
    // another's forced fetch would drop this one's note. In git's own folder,
    // which the repo's worktrees share as they do the notes.
    let shared = root.join(git(&root, &["rev-parse", "--git-common-dir"])?);
    let Some(_lock) = Lock::wait(&shared.join("shared-ci-push.lock"))? else {
        eprintln!("shared-ci push: stopped, {branch} not pushed");
        return Ok(130);
    };
    // The remote's notes first, so this push only adds to them.
    notes::lanes_fetched(&root, settings.remote).ok();
    git(
        &root,
        &[
            "-c",
            "user.name=ci/push",
            "-c",
            "user.email=ci@localhost",
            "notes",
            &format!("--ref={NOTES}"),
            "add",
            "-f",
            "-m",
            filter,
            &full,
        ],
    )?;
    let mut code = 0;
    for remote in remotes {
        // The remote's notes are the ones kept; the run origin's follow them,
        // forced, so a push that failed half way never leaves them apart.
        let notes = if remote == settings.remote {
            format!("{NOTES}:{NOTES}")
        } else {
            format!("+{NOTES}:{NOTES}")
        };
        let branch_ref = format!("refs/heads/{branch}:refs/heads/{branch}");
        match git(
            &root,
            &["push", "-q", "--atomic", remote, &branch_ref, &notes],
        ) {
            Ok(_) => {
                println!("shared-ci push: {branch} at {short}, lane {filter}, pushed to {remote}")
            }
            Err(error) => {
                eprintln!("shared-ci push: {branch} not pushed to {remote}: {error:#}");
                code = 1;
            }
        }
    }
    Ok(code)
}
