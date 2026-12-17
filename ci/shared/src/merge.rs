//! `merge <hash> <source-branch> <target-branch>`: a green hash merged into
//! main, the one way main moves, run from the project's repo by main's own
//! xtask (the hop to `<remote>/<main>` after a fetch): merged, green code,
//! never HEAD's, which may be a red branch's.
//!
//! A task's branch or the instruction files' merges into main, the one
//! target. Refused (exit 1, one line why, nothing merged) unless the hash
//! is the source's tip on the remote and its own mark, fetched from the run
//! Mac's checkout, is green. Merged in a worktree of its own (`--no-ff
//! --no-edit`), main pushed, then read back holding the hash; the run
//! checkout's origin brought to it (the settings' run origin, else main
//! here); then the source deleted on the remote, in the run origin, here and
//! in the run Mac's checkout, and the worktree removed. A cleanup that fails
//! is said and the rest goes on. Exits 0 only after a merge read back, 2 on
//! a wrong call, 130 stopped before it.

use std::{env, ffi::OsString, path::Path, path::PathBuf};

use anyhow::Result;

use crate::{
    Settings,
    git::{self, git},
    hop::{self, Hop},
    log, notes,
    steps::{self, Outcome},
};

const USAGE: &str =
    "usage: cargo xtask merge <hash> <source-branch> <target-branch>, from the project's repo";

/// The word `merge`: main fetched, hopped to its xtask, then the merge.
pub fn merge(settings: &Settings, args: &[OsString]) -> Result<u8> {
    let words: Option<Vec<&str>> = args.iter().map(|arg| arg.to_str()).collect();
    let Some([_, hash, source, target]) = words.as_deref() else {
        eprintln!("{USAGE}");
        return Ok(2);
    };
    let root = match git::root() {
        Ok(root) => root,
        Err(error) => {
            eprintln!("shared-ci merge: {error:#}");
            return Ok(2);
        }
    };
    if [source, target]
        .iter()
        .any(|name| git(&root, &["check-ref-format", "--branch", name]).is_err())
    {
        eprintln!("{USAGE}");
        return Ok(2);
    }
    let main = format!("refs/remotes/{}/{}", settings.remote, settings.main);
    // The outer fetches main; the inner, hopped already, merges at it.
    if env::var_os(hop::MARK).is_none()
        && git(&root, &["fetch", "-q", settings.remote, settings.main]).is_err()
    {
        eprintln!(
            "shared-ci merge: {hash} not merged: {} not fetched from {}",
            settings.main, settings.remote
        );
        return Ok(1);
    }
    match hop::to_revision(&root, args, &main) {
        Ok(Hop::Here) => {}
        Ok(Hop::Stopped) => return Ok(130),
        Err(error) => {
            eprintln!("shared-ci merge: {error:#}");
            return Ok(2);
        }
    }
    let merge = Merge {
        settings,
        root: &root,
        hash,
        source,
        target,
    };
    Ok(match merge.go() {
        Ok(()) => 0,
        Err(Refused(code)) => code,
    })
}

/// The merge ended with this exit code, its words said.
struct Refused(u8);

/// A merge under way.
struct Merge<'a> {
    settings: &'a Settings,
    root: &'a Path,
    hash: &'a str,
    source: &'a str,
    target: &'a str,
}

/// A worktree removed when dropped, on every way out.
struct Worktree<'a> {
    root: &'a Path,
    at: PathBuf,
}

impl Drop for Worktree<'_> {
    fn drop(&mut self) {
        git::worktree_removed(self.root, &self.at);
    }
}

impl Merge<'_> {
    /// Nothing merged: the one line why.
    fn refused(&self, why: &str) -> Refused {
        eprintln!("shared-ci merge: {} not merged: {why}", self.hash);
        Refused(1)
    }

    /// A cleanup step that failed, said; the rest goes on.
    fn left(why: &str) {
        eprintln!("shared-ci merge: {why}");
    }

    fn git(&self, args: &[&str]) -> Result<String> {
        git(self.root, args)
    }

    fn go(&self) -> Result<(), Refused> {
        let (settings, source, target) = (self.settings, self.source, self.target);
        let remote = settings.remote;
        if target != settings.main {
            return Err(self.refused(&format!(
                "merges go into {} alone, not {target}",
                settings.main
            )));
        }
        if !git::is_task_branch(source) {
            return Err(self.refused(&format!(
                "only a task's branch (e<N>t<M>-words) or the instruction files' (claude-words) merges into {}",
                settings.main
            )));
        }
        if self.git(&["fetch", "-q", remote, source, target]).is_err() {
            return Err(self.refused(&format!("{source} or {target} not fetched from {remote}")));
        }
        let full = git::full_hash(self.root, self.hash)
            .map_err(|_| self.refused(&format!("not in {}", self.root.display())))?;
        let short = |rev: &str| {
            self.git(&["rev-parse", "--short=8", rev])
                .unwrap_or_default()
        };
        let hash = short(&full);
        let tip = self
            .git(&["rev-parse", &format!("refs/remotes/{remote}/{source}")])
            .unwrap_or_default();
        if tip != full {
            return Err(self.refused(&format!("the tip of {source} is {}", short(&tip))));
        }

        // The verdicts, from the run Mac's checkout: here, or over ssh.
        let on_run_mac = log::mac_of() == settings.run_mac;
        let runs = if on_run_mac {
            env::var("HOME").unwrap_or_default() + "/" + settings.run_repo
        } else {
            format!("{}:{}", log::alias_of(settings.run_mac), settings.run_repo)
        };
        if self
            .git(&["fetch", "-q", &runs, "+refs/notes/ci:refs/notes/ci"])
            .is_err()
        {
            return Err(self.refused(&format!("no verdicts fetched from {runs}")));
        }
        let verdict = notes::verdict_of(self.root, &hash);
        if verdict.is_empty() {
            return Err(self.refused("unmarked, no run's verdict on it"));
        }
        if !verdict.starts_with("green:") {
            let kind = verdict.split(':').next().unwrap_or_default();
            return Err(self.refused(&format!("its verdict is {kind}")));
        }

        // The merge, in a worktree of its own, removed on every way out.
        let merged = format!("refs/remotes/{remote}/{target}");
        let base = self
            .git(&["rev-parse", &merged])
            .map_err(|_| self.refused(&format!("{target} not read")))?;
        let worktree = Worktree {
            root: self.root,
            at: self
                .root
                .join(format!("target/ci/merge-{}", std::process::id())),
        };
        if git::worktree(self.root, &worktree.at, &base).is_err() {
            return Err(self.refused(&format!("no worktree made at {}", worktree.at.display())));
        }
        let message = format!("Merge branch '{source}'");
        let at = &worktree.at;
        if git(
            at,
            &["merge", "-q", "--no-ff", "--no-edit", "-m", &message, &full],
        )
        .is_err()
        {
            git(at, &["merge", "--abort"]).ok();
            return Err(self.refused(&format!("it does not merge cleanly into {target}")));
        }
        if git(
            at,
            &["push", "-q", remote, &format!("HEAD:refs/heads/{target}")],
        )
        .is_err()
        {
            return Err(self.refused(&format!(
                "the push of {target} to {remote} failed (moved meanwhile? run it again)"
            )));
        }
        let read_back = self.git(&["fetch", "-q", remote, target]).is_ok()
            && self
                .git(&["merge-base", "--is-ancestor", &full, &merged])
                .is_ok();
        if !read_back {
            eprintln!(
                "shared-ci merge: {hash} pushed into {target}, but not read back there: look before anything else"
            );
            return Err(Refused(1));
        }
        println!(
            "shared-ci merge: {hash} ({source}) merged into {target}, now {}",
            short(&merged)
        );
        drop(worktree);

        self.main_moved(&merged);
        self.source_deleted(&full, &hash, &runs, on_run_mac);
        Ok(())
    }

    /// The run checkout's origin brought to the merged main, so its runs and
    /// its watcher read it: pushed there, or this repo's own main
    /// fast-forwarded, in the worktree that has it checked out where that
    /// one is clean.
    fn main_moved(&self, merged: &str) {
        let (remote, target) = (self.settings.remote, self.target);
        if let Some(origin) = self.settings.run_origin {
            if self
                .git(&[
                    "push",
                    "-q",
                    origin,
                    &format!("{merged}:refs/heads/{target}"),
                ])
                .is_err()
            {
                Self::left(&format!(
                    "{target} not pushed to {origin}: the runs read an old {target}"
                ));
            }
            return;
        }
        let branch = format!("branch refs/heads/{target}");
        let listed = self
            .git(&["worktree", "list", "--porcelain"])
            .unwrap_or_default();
        let mut home = None;
        let mut at = None;
        for line in listed.lines() {
            if let Some(path) = line.strip_prefix("worktree ") {
                at = Some(path);
            } else if line == branch {
                home = at;
            }
        }
        let behind = format!("{target} here not moved: it is not behind {remote}'s alone");
        match home {
            None => {
                if self
                    .git(&["fetch", "-q", remote, &format!("{target}:{target}")])
                    .is_err()
                {
                    Self::left(&behind);
                }
            }
            Some(home) => {
                let home = Path::new(home);
                let changed = git(home, &["status", "--porcelain", "--untracked-files=no"])
                    .map_or(true, |status| !status.is_empty());
                if changed {
                    Self::left(&format!(
                        "{target} here not moved: {} has changes (commit or stash, then git merge --ff-only {remote}/{target} there)",
                        home.display()
                    ));
                } else if git(home, &["merge", "-q", "--ff-only", merged]).is_err() {
                    Self::left(&behind);
                }
            }
        }
    }

    /// The source, gone, only where its tip is still the merged hash (a
    /// commit pushed after it is kept): on the remote, in the run origin,
    /// here and in the run Mac's checkout.
    fn source_deleted(&self, full: &str, hash: &str, runs: &str, on_run_mac: bool) {
        let source = self.source;
        let lease = format!("--force-with-lease=refs/heads/{source}:{full}");
        let mut remotes = vec![self.settings.remote];
        remotes.extend(self.settings.run_origin);
        for remote in remotes {
            if self
                .git(&["push", "-q", &lease, remote, "--delete", source])
                .is_err()
            {
                Self::left(&format!(
                    "{source} left on {remote}: its deletion failed, or its tip there is not {hash}"
                ));
            }
        }
        if let Ok(here) = self.git(&[
            "rev-parse",
            "-q",
            "--verify",
            &format!("refs/heads/{source}"),
        ]) {
            if here != full {
                Self::left(&format!("{source} kept here: its tip is not {hash}"));
            } else if self.git(&["branch", "-q", "-D", source]).is_err() {
                Self::left(&format!(
                    "{source} kept here: it is checked out (switch away, then git branch -d {source})"
                ));
            }
        }
        // And in the run checkout, or its next fetch brings the source back.
        let prune = format!(
            "cd {} && for ref in {} {}; do ! git show-ref -q --verify \"$ref\" || git update-ref -d \"$ref\"; done",
            log::quoted(self.settings.run_repo),
            log::quoted(&format!("refs/heads/{source}")),
            log::quoted(&format!("refs/remotes/origin/{source}")),
        );
        let mut command = if on_run_mac {
            let mut bash = steps::command("bash");
            bash.args(["-c", &prune])
                .current_dir(env::var_os("HOME").unwrap_or_default());
            bash
        } else {
            let mut ssh = steps::command("ssh");
            ssh.arg(log::alias_of(self.settings.run_mac)).arg(&prune);
            ssh
        };
        let pruned = steps::run(&mut command, None);
        if !matches!(pruned, Ok(Outcome::Exited(status)) if status.success()) {
            Self::left(&format!("{source} left in {runs}"));
        }
    }
}
