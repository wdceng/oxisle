//! A hash's mark (`git notes --ref=ci`): its verdict, a blank line, then
//! the run lines that gave it; and its lane note (`--ref=ci-lane`), the
//! filter its browser change's tests go by.

use std::{
    fmt,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, bail};

use crate::{
    Settings,
    git::{self, git},
    lock::Lock,
    log, steps,
};

/// The red line a run before `v1.50.0` wrote for a browser change with no
/// lane note, read in the marks of a branch pinned to one.
pub const LANE_NOT_RUN: &str = "a browser change, its lane not run";
/// The marks' ref: each hash's verdict and lines.
pub const MARKS: &str = "refs/notes/ci";
/// The lane notes' ref: each browser change's filter.
pub const LANES: &str = "refs/notes/ci-lane";

/// A fetch's refspec for a notes ref, forced: the other side's are the ones.
fn forced(notes: &str) -> String {
    format!("+{notes}:{notes}")
}

/// The run Mac's checkout, where the marks are made.
#[derive(Debug)]
pub enum Runs {
    /// This is the run Mac: the checkout's path here.
    Here(PathBuf),
    /// Another Mac: the run Mac's ssh alias, the checkout under its home.
    Over { alias: String, repo: &'static str },
}

impl fmt::Display for Runs {
    /// As git fetches from it: a path, or `alias:path`.
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Here(path) => write!(out, "{}", path.display()),
            Self::Over { alias, repo } => write!(out, "{alias}:{repo}"),
        }
    }
}

impl Runs {
    /// A shell line run from the home folder on the run Mac, not started.
    pub fn shell(&self, line: &str) -> Command {
        match self {
            Self::Here(_) => {
                let mut bash = steps::command("bash");
                bash.args(["-c", line]);
                if let Ok(home) = log::home() {
                    bash.current_dir(home);
                }
                bash
            }
            Self::Over { alias, .. } => {
                let mut ssh = steps::command("ssh");
                ssh.arg(alias).arg(line);
                ssh
            }
        }
    }
}

/// The run Mac's checkout, from the settings and this Mac.
pub fn runs(settings: &Settings) -> Result<Runs> {
    Ok(if log::mac_of() == settings.run_mac {
        Runs::Here(log::home()?.join(settings.run_repo))
    } else {
        Runs::Over {
            alias: log::alias_of(settings.run_mac),
            repo: settings.run_repo,
        }
    })
}

/// The marks fetched here from the run Mac's checkout (`runs`); a checkout
/// that marked nothing yet has none to fetch.
pub fn fetched(root: &Path, runs: &Runs) -> Result<()> {
    match git(root, &["fetch", "-q", &runs.to_string(), &forced(MARKS)]) {
        Err(error) if format!("{error:#}").contains("couldn't find remote ref") => Ok(()),
        fetched => fetched.map(drop),
    }
}

/// The lane notes fetched here from `remote`: in a repo `push` works in,
/// under `lanes_lock` alone.
pub fn lanes_fetched(root: &Path, remote: &str) -> Result<()> {
    git(root, &["fetch", "-q", remote, &forced(LANES)]).map(drop)
}

/// The lock of a repo's lane notes, from their fetch to their push: another
/// word's forced fetch would drop the note a push just wrote. `None` where a
/// stop came first.
pub fn lanes_lock(root: &Path) -> Result<Option<Lock>> {
    Lock::wait(&git::shared(root)?.join("shared-ci-push.lock"))
}

/// What a hash's mark says: its verdict's first words, written and read
/// here alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// By a run of its own.
    Green,
    /// Green, taken from an earlier hash's own run.
    Carried,
    Red,
    /// Green but for the lane its lane note names, not run yet.
    Waiting,
}

impl Mark {
    /// Every kind, `Carried` before `Green`, whose words open its own.
    const ALL: [Self; 4] = [Self::Carried, Self::Green, Self::Red, Self::Waiting];

    /// The words its verdict opens with.
    fn words(self) -> &'static str {
        match self {
            Self::Green => "green:",
            Self::Carried => "green: carried",
            Self::Red => "red:",
            Self::Waiting => "waiting:",
        }
    }

    /// The verdict's line, `what` after its words.
    pub fn verdict(self, what: &str) -> String {
        format!("{} {what}", self.words())
    }

    /// The kind of a verdict's line; `None` where there is none, or one no
    /// run writes.
    pub fn of(verdict: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mark| {
            verdict
                .strip_prefix(mark.words())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
    }

    /// Whether the hash is green, by its own run or carried.
    pub fn is_green(self) -> bool {
        match self {
            Self::Green | Self::Carried => true,
            Self::Red | Self::Waiting => false,
        }
    }
}

/// A hash's verdict, the first line of its mark; empty where it has none.
pub fn verdict_of(root: &Path, hash: &str) -> String {
    note(root, MARKS, hash)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// The run lines of a hash's mark.
pub fn lines_of(root: &Path, hash: &str) -> Vec<String> {
    note(root, MARKS, hash)
        .split_once("\n\n")
        .map(|(_, lines)| lines.lines().map(str::to_owned).collect())
        .unwrap_or_default()
}

/// A hash's whole mark, as `git notes` gives it; empty where it has none.
pub fn mark_of(root: &Path, hash: &str) -> String {
    note(root, MARKS, hash)
}

/// Whether a hash red for its lane not run alone has a lane note now, one
/// that names tests (fetched already).
pub fn lane_note_came(root: &Path, hash: &str) -> bool {
    lane_filter(root, hash).is_some() && red_unnamed(root, hash)
}

/// Whether a hash is red for its lane not run alone (`LANE_NOT_RUN`).
pub fn red_unnamed(root: &Path, hash: &str) -> bool {
    let gone = format!(" red: {LANE_NOT_RUN}");
    let reds: Vec<String> = lines_of(root, hash)
        .into_iter()
        .filter(|line| field(line, 7) == "red:")
        .collect();
    !reds.is_empty() && reds.iter().all(|line| line.contains(&gone))
}

/// The filter of a hash's lane note as it is here, its first line, trimmed;
/// `None` where it has none, or it says `none`.
pub fn lane_filter(root: &Path, hash: &str) -> Option<String> {
    let note = note(root, LANES, hash);
    let filter = note.lines().next().unwrap_or_default().trim();
    (!filter.is_empty() && filter != "none").then(|| filter.to_owned())
}

/// The commits with a lane note here, `none` too: their full hashes.
pub fn lanes_noted(root: &Path) -> Vec<String> {
    git(root, &["notes", &format!("--ref={LANES}"), "list"])
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(_, commit)| commit.to_owned())
        .collect()
}

/// The hash a carried verdict names (`green: carried from <hash>, <why>`).
pub fn carried_from(verdict: &str) -> Option<&str> {
    let rest = verdict.strip_prefix(Mark::Carried.words())?;
    rest.strip_prefix(" from ")?.split([',', ' ']).next()
}

/// The key the watcher keeps for a start of `key` (a hash, its test's name
/// after it where its mark or its red waits for one), `queue` reads both.
pub fn key(hash: &str, filter: Option<&str>) -> String {
    filter.map_or_else(|| hash.to_owned(), |filter| format!("{hash} {filter}"))
}

/// The key of a start that left no mark, to be tried once more: no filter
/// has a `;`.
pub fn once_more(key: &str) -> String {
    format!("{key}; again")
}

/// The command that names a browser change's test, as every word says it.
pub fn name_its_test(branch: &str) -> String {
    format!("cargo xtask push {branch} --lane '<part of a test's name>'")
}

/// Whether a hash has a lane note here, `none` too: it came by `push`.
pub fn lane_noted(root: &Path, hash: &str) -> bool {
    !note(root, LANES, hash).is_empty()
}

/// A note's text under the notes ref `notes`; empty where there is none.
fn note(root: &Path, notes: &str, hash: &str) -> String {
    git(root, &["notes", &format!("--ref={notes}"), "show", hash]).unwrap_or_default()
}

/// The verdict marked on the hash: `<verdict>: <what>`, a blank line, the lines.
pub fn mark(root: &Path, hash: &str, verdict: &str, lines: &[String]) -> Result<()> {
    let mut adding = steps::command("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "user.name=ci/run",
            "-c",
            "user.email=ci@localhost",
            "notes",
            &format!("--ref={MARKS}"),
            "add",
            "-f",
            "-F",
            "-",
            hash,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("git did not start")?;
    let text = format!("{verdict}\n\n{}\n", lines.join("\n"));
    adding
        .stdin
        .take()
        .context("git took no input")?
        .write_all(text.as_bytes())
        .context("git took no input")?;
    if !adding.wait().context("git not waited for")?.success() {
        bail!("the verdict not marked on {hash}");
    }
    Ok(())
}

/// A line's words: `<date> <time> <hash> <branch> <run> <mac> <verdict>: …`.
pub fn field(line: &str, at: usize) -> &str {
    line.split_whitespace().nth(at - 1).unwrap_or_default()
}

/// Whether a run line can name `filter` and be read back by `filter_of`:
/// not empty, no space and no `;` in it.
pub fn is_filter(filter: &str) -> bool {
    !filter.is_empty() && !filter.contains(|c: char| c.is_whitespace() || c == ';')
}

/// Whether one of the run lines ran the filter `wanted` (`all`: the whole
/// lane), by itself or with the whole lane.
pub fn filter_ran(wanted: &str, lines: &[String]) -> bool {
    lines.iter().any(|line| {
        let filter = filter_of(line);
        if filter.is_empty() {
            !line.contains(LANE_NOT_RUN)
                && !matches!(
                    field(line, 5),
                    "check"
                        | "suite"
                        | "wasm"
                        | "lint"
                        | "app"
                        | "ios-unit"
                        | "android-unit"
                        | "native-ios-unit"
                        | "native-android-unit"
                        | "advisories"
                )
        } else {
            filter == wanted
        }
    })
}

/// The filter a run line names (`; filter <word>`); empty where none.
pub fn filter_of(line: &str) -> &str {
    line.find("; filter ")
        .map(|at| &line[at + 9..])
        .map(|rest| {
            let end = rest.find([' ', ';']).unwrap_or(rest.len());
            &rest[..end]
        })
        .unwrap_or_default()
}

/// A mark's run lines, an earlier run's first, each run kept by its part
/// and its filter: a later line of the same part and filter takes the
/// earlier one's place, another filter's stays; in the order each part and
/// filter first ran.
pub fn latest(lines: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut kept: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let key = format!("{} {}", field(&line, 5), filter_of(&line));
        match kept.iter_mut().find(|(at, _)| *at == key) {
            Some((_, text)) => *text = line,
            None => kept.push((key, line)),
        }
    }
    kept.into_iter().map(|(_, line)| line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verdict_is_read_as_it_was_written() {
        for (mark, line, green) in [
            (Mark::Green, "green: suite", true),
            (Mark::Carried, "green: carried suite", true),
            (Mark::Red, "red: suite", false),
            (Mark::Waiting, "waiting: suite", false),
        ] {
            assert_eq!(mark.verdict("suite"), line);
            assert_eq!(Mark::of(line), Some(mark), "{line}");
            assert_eq!(mark.is_green(), green, "{line}");
        }
        assert_eq!(Mark::of(""), None);
        assert_eq!(Mark::of("greenish: suite"), None);
        assert_eq!(Mark::of("green: carriedaway"), Some(Mark::Green));
        assert_eq!(
            carried_from(&Mark::Carried.verdict("from 0123abcd, only docs")),
            Some("0123abcd")
        );
        assert_eq!(carried_from("green: suite"), None);
    }

    /// Only a lane's own line runs the whole lane (`all`), never another
    /// part's, nor the line that says the lane was not run.
    #[test]
    fn a_part_that_is_no_lane_never_runs_the_lane_notes_filter() {
        let line = |run: &str, words: &str| format!("d t h b {run} M5 {words}");
        for part in [
            "check",
            "suite",
            "wasm",
            "lint",
            "app",
            "ios-unit",
            "android-unit",
            "native-ios-unit",
            "native-android-unit",
            "advisories",
        ] {
            assert!(
                !filter_ran("all", &[line(part, "green: 1 passed")]),
                "{part}"
            );
        }
        let not_run = line("firefox", &format!("red: {LANE_NOT_RUN}"));
        assert!(!filter_ran("all", &[not_run]));
        let one = line("firefox", "green: 1 passed; filter moves");
        assert!(!filter_ran("all", std::slice::from_ref(&one)));
        assert!(filter_ran("moves", &[one]));
        let whole = [line("firefox", "green: 9 passed")];
        assert!(filter_ran("all", &whole) && filter_ran("moves", &whole));
    }

    #[test]
    fn a_rerun_of_a_part_and_filter_takes_its_place() {
        let lines = [
            "d t h b suite M5 green: 1 passed",
            "d t h b firefox M5 red: 0 passed; filter moves (out)",
            "d t h b firefox M5 green: 2 passed; filter other",
            "",
            "d t h b firefox M5 green: 3 passed; filter moves",
        ]
        .map(str::to_owned);
        assert_eq!(
            latest(lines),
            [
                "d t h b suite M5 green: 1 passed",
                "d t h b firefox M5 green: 3 passed; filter moves",
                "d t h b firefox M5 green: 2 passed; filter other",
            ]
        );
        assert_eq!(filter_of("a; filter moves (x)"), "moves");
        assert_eq!(filter_of("a; filter moves; b"), "moves");
        assert_eq!(filter_of("no filter here"), "");
        for (filter, said) in [("moves", true), ("a b", false), ("a;b", false), ("", false)] {
            assert_eq!(is_filter(filter), said, "{filter}");
        }
    }
}
