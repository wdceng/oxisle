//! `merge <hash> <source-branch> <target-branch>`: a green hash merged into
//! main, the one way main moves, run from the project's repo by main's own
//! xtask (the hop to `<remote>/<main>` after a fetch): merged, green code,
//! never HEAD's, which may be a red branch's.
//!
//! A task's branch or the instruction files' merges into main, the one
//! target. Refused (exit 1, one line why, nothing merged) unless the hash
//! is the source's tip on the remote and its own mark, fetched from the run
//! Mac's checkout, is green. Merged in a worktree of its own (`--no-ff
//! --no-edit`, the task list row by row: `rows`), main pushed, then read
//! back holding the hash; the settings' run origin and main here brought to
//! it; then the source deleted on the remote, in the run origin, here (a
//! clean checkout of it switched to main first) and in the run Mac's
//! checkout, and the worktree removed. A cleanup that fails
//! is said and the rest goes on. Exits 0 only after a merge read back, 2 on
//! a wrong call, 130 stopped before the push.

use std::{env, ffi::OsString, path::Path, path::PathBuf};

use anyhow::Result;

use crate::{
    Settings,
    git::{self, git},
    hop::{self, Hop},
    lock, log, notes, rows,
    steps::{self, Outcome},
    words,
};

const USAGE: &str =
    "usage: cargo xtask merge <hash> <source-branch> <target-branch>, from the project's repo";

/// The word `merge`: main fetched, hopped to its xtask, then the merge.
pub fn merge(settings: &Settings, args: &[OsString]) -> Result<u8> {
    let words = words::texts(args);
    let Some([_, hash, source, target]) = words.as_deref() else {
        eprintln!("{USAGE}");
        return Ok(2);
    };
    let root = match git::root_for("merge") {
        Ok(root) => root,
        Err(code) => return Ok(code),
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
    /// Nothing merged: the one line why; a TERM, an INT or a HUP the why
    /// where one came (it stops git's child too).
    fn refused(&self, why: &str) -> Refused {
        if steps::stopped() {
            eprintln!("shared-ci merge: {} not merged: stopped", self.hash);
            return Refused(130);
        }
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
        if let Err(error) = self.git(&["fetch", "-q", remote, source, target]) {
            return Err(self.refused(&format!(
                "{source} or {target} not fetched from {remote}: {error:#}"
            )));
        }
        let full = git::full_hash(self.root, self.hash)
            .map_err(|_| self.refused(&format!("not in {}", self.root.display())))?;
        let short = |rev: &str| git::short(self.root, rev).unwrap_or_default();
        let hash = short(&full);
        let tip_ref = format!("refs/remotes/{remote}/{source}");
        let tip = self
            .git(&["rev-parse", &tip_ref])
            .map_err(|error| self.refused(&format!("no {tip_ref} after the fetch: {error:#}")))?;
        if tip != full {
            return Err(self.refused(&format!("the tip of {source} is {}", short(&tip))));
        }

        // The verdicts, from the run Mac's checkout: here, or over ssh.
        let runs = notes::runs(settings)
            .map_err(|error| self.refused(&format!("no run checkout: {error:#}")))?;
        if let Err(error) = notes::fetched(self.root, &runs) {
            return Err(self.refused(&format!("no verdicts fetched from {runs}: {error:#}")));
        }
        let verdict = notes::verdict_of(self.root, &hash);
        if verdict.is_empty() {
            return Err(self.refused("unmarked, no run's verdict on it"));
        }
        if !notes::Mark::of(&verdict).is_some_and(notes::Mark::is_green) {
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
            at: lock::ci_dir(self.root).join(format!("merge-{}", std::process::id())),
        };
        if let Err(error) = git::worktree(self.root, &worktree.at, &base) {
            return Err(self.refused(&format!(
                "no worktree made at {}: {error:#}",
                worktree.at.display()
            )));
        }
        let message = format!("Merge branch '{source}'");
        let at = &worktree.at;
        let by_rows = rows::merging(&lock::ci_dir(self.root), rows::On::Main)
            .map_err(|error| self.refused(&format!("{error:#}")))?;
        let mut merging: Vec<&str> = by_rows.iter().map(String::as_str).collect();
        merging.extend(["merge", "-q", "--no-ff", "--no-edit", "-m", &message, &full]);
        if git(at, &merging).is_err() {
            git(at, &["merge", "--abort"]).ok();
            let files = match rows::clash(self.root, &base, &full) {
                Ok(Some(files)) => format!(": {files}"),
                Ok(None) | Err(_) => String::new(),
            };
            return Err(self.refused(&format!("it does not merge cleanly into {target}{files}")));
        }
        // The last point a stop leaves nothing merged.
        if steps::stopped() {
            return Err(self.refused(crate::lanes::STOPPED));
        }
        // The remote read back whatever the push said: a stop or a lost
        // connection can come after it took the push.
        let pushed = git(
            at,
            &["push", "-q", remote, &format!("HEAD:refs/heads/{target}")],
        );
        let fetched = self.git(&["fetch", "-q", remote, target]).is_ok();
        let read_back = fetched
            && self
                .git(&["merge-base", "--is-ancestor", &full, &merged])
                .is_ok();
        if let Err(error) = &pushed
            && !read_back
        {
            if !fetched {
                eprintln!(
                    "shared-ci merge: the push of {target} to {remote} failed, and {target} could not be read back: look before anything else: {error:#}"
                );
                return Err(Refused(1));
            }
            return Err(self.refused(&format!(
                "the push of {target} to {remote} failed: {error:#}"
            )));
        }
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
        self.source_deleted(&full, &hash, &runs);
        Ok(())
    }

    /// The merged main brought to the run checkout's origin where it is a
    /// repo of its own, so its runs and its watcher read it; and to this
    /// repo's own main, which the next task starts from: fast-forwarded, in
    /// the worktree that has it checked out, its edits not committed kept,
    /// but where the merge changes a file they are in (git refuses it).
    fn main_moved(&self, merged: &str) {
        let (remote, target) = (self.settings.remote, self.target);
        if let Some(origin) = self.settings.run_origin
            && self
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
        let behind = format!("{target} here not moved: it is not behind {remote}'s alone");
        match self.checked_out_at(target) {
            None => {
                if self
                    .git(&["fetch", "-q", remote, &format!("{target}:{target}")])
                    .is_err()
                {
                    Self::left(&behind);
                }
            }
            Some(home) => {
                let home = home.as_path();
                if git(home, &["merge", "-q", "--ff-only", merged]).is_ok() {
                    return;
                }
                if changed(home) {
                    Self::left(&format!(
                        "{target} here not moved: {} has changes (commit them, then git merge --ff-only {remote}/{target} there)",
                        home.display()
                    ));
                } else {
                    Self::left(&behind);
                }
            }
        }
    }

    /// The worktree here that has `branch` checked out, if one has.
    fn checked_out_at(&self, branch: &str) -> Option<PathBuf> {
        let branch = format!("branch refs/heads/{branch}");
        let listed = self
            .git(&["worktree", "list", "--porcelain"])
            .unwrap_or_default();
        let mut at = None;
        for line in listed.lines() {
            if let Some(path) = line.strip_prefix("worktree ") {
                at = Some(path);
            } else if line == branch {
                return at.map(PathBuf::from);
            }
        }
        None
    }

    /// A worktree that has the source checked out, clean, switched to the
    /// target (moved to the merged one already); one with changes left.
    fn switched_to_target(&self, source: &str) -> Result<()> {
        let Some(home) = self.checked_out_at(source) else {
            return Ok(());
        };
        if changed(&home) {
            anyhow::bail!("{} has changes", home.display());
        }
        git(&home, &["switch", "-q", self.target]).map(drop)
    }

    /// The source, gone, only where its tip is still the merged hash (a
    /// commit pushed after it is kept): on the remote, in the run origin,
    /// here and in the run Mac's checkout.
    fn source_deleted(&self, full: &str, hash: &str, runs: &notes::Runs) {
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
            } else if self.switched_to_target(source).is_err()
                || self.git(&["branch", "-q", "-D", source]).is_err()
            {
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
        let pruned = steps::run(&mut runs.shell(&prune), None);
        if !matches!(pruned, Ok(Outcome::Exited(status)) if status.success()) {
            Self::left(&format!("{source} left in {runs}"));
        }
    }
}

/// Whether a worktree has edits not committed, or cannot say.
fn changed(at: &Path) -> bool {
    git::uncommitted(at).map_or(true, |files| !files.is_empty())
}
