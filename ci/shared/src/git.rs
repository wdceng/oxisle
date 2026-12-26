//! git, as every part here calls it.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};

use crate::steps;

/// A fetch or a push that stands still for a minute given up, over https
/// and over ssh.
pub const NETWORK: [&str; 6] = [
    "-c",
    "http.lowSpeedLimit=1000",
    "-c",
    "http.lowSpeedTime=60",
    "-c",
    "core.sshCommand=ssh -o ConnectTimeout=30 -o ServerAliveInterval=15 -o ServerAliveCountMax=4",
];

/// git's output in `root`, trimmed; its own words where it failed. Paths
/// as they are, never quoted (a `ć` in a name matches its glob).
pub fn git(root: &Path, args: &[&str]) -> Result<String> {
    let out = steps::command("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "core.quotePath=false"])
        .args(NETWORK)
        .args(args)
        .output()
        .context("git did not start")?;
    if !out.status.success() {
        bail!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// The repo this process runs in: its top folder.
pub fn root() -> Result<PathBuf> {
    git(Path::new("."), &["rev-parse", "--show-toplevel"])
        .map(PathBuf::from)
        .context("not in a git repo: run it from the project's repo")
}

/// The repo the word `word` runs in; else why not, said, and the exit 2.
pub fn root_for(word: &str) -> Result<PathBuf, u8> {
    root().map_err(|error| {
        eprintln!("shared-ci {word}: {error:#}");
        2
    })
}

/// A revision's short hash, as every line and mark names it.
pub fn short(root: &Path, rev: &str) -> Result<String> {
    git(root, &["rev-parse", "--short=8", rev])
}

/// The folder git keeps for the repo, which all its worktrees share, their
/// refs and notes too.
pub fn shared(root: &Path) -> Result<PathBuf> {
    git(root, &["rev-parse", "--git-common-dir"]).map(|folder| root.join(folder))
}

/// The task branches of `remote` as fetched here whose tips `main` does not
/// hold, the oldest first: each tip's full hash and its branch.
pub fn task_tips(root: &Path, remote: &str, main: &str) -> Result<Vec<(String, String)>> {
    let folder = format!("refs/remotes/{remote}/");
    let tips = git(
        root,
        &[
            "for-each-ref",
            "--sort=committerdate",
            "--no-merged",
            main,
            "--format=%(objectname) %(refname)",
            &folder,
        ],
    )?;
    Ok(tips
        .lines()
        .filter_map(|tip| {
            let (full, name) = tip.split_once(' ')?;
            let branch = name.strip_prefix(&folder)?;
            is_task_branch(branch).then(|| (full.to_owned(), branch.to_owned()))
        })
        .collect())
}

/// The tracked files of the checkout `at` with edits not committed, staged
/// or not. A file never added is not among them.
pub fn uncommitted(at: &Path) -> Result<Vec<String>> {
    let files = git(at, &["diff", "--no-renames", "--name-only", "HEAD"])?;
    Ok(files.lines().map(str::to_owned).collect())
}

/// Whether a branch is one the runs and the merge take: a task's
/// (`e<N>t<M>…`) or the instruction files' (`claude-…`).
pub fn is_task_branch(name: &str) -> bool {
    task_of(name).is_some() || name.starts_with("claude-")
}

/// A task branch's epic, task and sub-task (`e2t7s3-words`), 0 where it has
/// none; `None` for a branch of no task's shape.
pub fn task_of(name: &str) -> Option<[u32; 3]> {
    let number = |rest: &str| {
        let end = rest.bytes().take_while(u8::is_ascii_digit).count();
        Some((rest[..end].parse::<u32>().ok()?, end))
    };
    let rest = name.strip_prefix('e')?;
    let (epic, end) = number(rest)?;
    let rest = rest[end..].strip_prefix('t')?;
    let (task, end) = number(rest)?;
    let step = rest[end..].strip_prefix('s').and_then(number);
    Some([epic, task, step.map_or(0, |(step, _)| step)])
}

/// `at` a detached worktree of `root` at `full`: the one there checked
/// out, else made again (missing, or broken by a stop mid-checkout).
pub fn worktree(root: &Path, at: &Path, full: &str) -> Result<()> {
    git(root, &["worktree", "prune"])?;
    if at.join(".git").is_file()
        && git(at, &["checkout", "-q", "--force", "--detach", full]).is_ok()
    {
        return Ok(());
    }
    if at.exists() {
        fs::remove_dir_all(at).with_context(|| format!("{} not removed", at.display()))?;
    }
    git(root, &["worktree", "prune"])?;
    let place = at
        .to_str()
        .with_context(|| format!("{}: not UTF-8", at.display()))?;
    git(
        root,
        &["worktree", "add", "-q", "--force", "--detach", place, full],
    )?;
    Ok(())
}

/// The worktree at `at` gone, its folder too; said where it stays.
pub fn worktree_removed(root: &Path, at: &Path) {
    let place = at.to_string_lossy();
    if git(root, &["worktree", "remove", "--force", &place]).is_err()
        && at.exists()
        && let Err(error) = fs::remove_dir_all(at)
    {
        eprintln!("{} left: {error}", at.display());
    }
    git(root, &["worktree", "prune"]).ok();
}

/// A revision's full hash, where it is a commit of this repo.
pub fn full_hash(root: &Path, revision: &str) -> Result<String> {
    git(
        root,
        &[
            "rev-parse",
            "-q",
            "--verify",
            &format!("{revision}^{{commit}}"),
        ],
    )
    .with_context(|| format!("{revision}: not a commit in {}", root.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_branch_is_a_tasks_or_the_instruction_files() {
        for (name, said) in [
            ("e2t7-words", true),
            ("e2t7s2-words", true),
            ("e12t3", true),
            ("claude-rules", true),
            ("e9-words", false),
            ("et1-words", false),
            ("e2t-words", false),
            ("main", false),
            ("claude", false),
        ] {
            assert_eq!(is_task_branch(name), said, "{name}");
        }
        assert_eq!(task_of("e12t3s4-words"), Some([12, 3, 4]));
        assert_eq!(task_of("e12t3-s4"), Some([12, 3, 0]));
        assert_eq!(task_of("claude-rules"), None);
    }
}
