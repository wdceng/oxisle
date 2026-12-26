//! `queue`: the task branches main does not hold yet, oldest first, each
//! with where it stands, from the project's repo: main's own verdict on
//! top, read from the marks, the lane notes and what the watcher keeps in
//! the run Mac's checkout (`target/ci/watch-*.txt`). No list is written.
//!
//! `queue --merge`: each green one that merges clean merged, one after
//! another, each a `merge` of its own process (it hops to the main of its
//! moment), then the list. One that holds another branch's commits no green
//! run has seen is left and named.
//!
//! `queue --take-main`: main merged into the branch checked out here, the
//! task list row by row as `merge` does; what clashes is left to be solved
//! and committed.
//!
//! Exits 0, 1 where something was not fetched or read, where a green clean
//! branch was not merged or main clashes, 2 on a wrong call, 130 stopped.

use std::{env, ffi::OsString, fmt, path::Path};

use anyhow::{Context, Result, bail};

use crate::{
    Settings, carry,
    git::{self, git},
    green,
    lanes::STOPPED,
    lock::{self, Lock},
    log,
    notes::{self, Mark},
    rows,
    steps::{self, Outcome},
    turns, words,
};

const USAGE: &str = "usage: cargo xtask queue [--merge|--take-main], from the project's repo";

/// Where a branch stands.
#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    /// In the queue, with what it waits for beyond its turn.
    Waiting(String),
    /// The watcher's run is on.
    Testing,
    /// It may be merged.
    Green,
    /// Its red lines.
    Red(Vec<String>),
    /// A browser change with no test named.
    Unnamed,
    /// Green, but these files do not merge into main.
    Clashes(String),
    /// Green, but it holds commits of this branch, which is not.
    Holds(String),
    /// Its run did not start, twice: why.
    NotStarted(String),
    /// The runs' repo has another tip of it, or none.
    NotThere(&'static str),
}

/// A task's branch main does not hold.
struct Entry {
    full: String,
    hash: String,
    branch: String,
    state: State,
}

impl fmt::Display for State {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Waiting(why) if why.is_empty() => write!(out, "waiting"),
            Self::Waiting(why) => write!(out, "waiting, {why}"),
            Self::Testing => write!(out, "testing"),
            Self::Green => write!(out, "green"),
            Self::Red(lines) => {
                write!(out, "red")?;
                for line in lines {
                    write!(out, "\n  {line}")?;
                }
                Ok(())
            }
            Self::Unnamed => write!(out, "needs its test named"),
            Self::Clashes(files) => write!(
                out,
                "clashes with main in {files}: on it, cargo xtask queue --take-main, solve, push"
            ),
            Self::Holds(other) => write!(out, "green, but holds commits of {other}, not green"),
            Self::NotStarted(why) => write!(out, "did not start: {why}"),
            Self::NotThere(origin) => write!(out, "not at the runs ({origin})"),
        }
    }
}

impl fmt::Display for Entry {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{} {}: {}", self.hash, self.branch, self.state)?;
        match self.state {
            State::Unnamed => write!(out, ": {}", notes::name_its_test(&self.branch)),
            State::NotThere(_) => write!(
                out,
                ": cargo xtask push {} --lane <part of a test's name|none>",
                self.branch
            ),
            _ => Ok(()),
        }
    }
}

/// The word `queue`.
pub fn queue(settings: &Settings, args: &[OsString]) -> Result<u8> {
    let texts = words::texts(args);
    let flag = match texts.as_deref() {
        Some([_]) => None,
        Some(&[_, flag @ ("--merge" | "--take-main")]) => Some(flag),
        _ => {
            eprintln!("{USAGE}");
            return Ok(2);
        }
    };
    let root = match git::root_for("queue") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    let done = match flag {
        Some("--take-main") => main_taken(settings, &root),
        Some(_) => merged(settings, &root),
        None => read(settings, &root).map(|entries| {
            said(&entries);
            0
        }),
    };
    match done {
        Ok(code) => Ok(code),
        Err(_) if steps::stopped() => Ok(130),
        Err(error) => {
            eprintln!("shared-ci queue: {error:#}");
            Ok(1)
        }
    }
}

/// The list printed.
fn said(entries: &[Entry]) {
    if entries.is_empty() {
        println!("no branch waits: main holds every one");
    }
    for entry in entries {
        println!("{entry}");
    }
}

/// Every green branch that merges clean merged, then the list as it is.
fn merged(settings: &Settings, root: &Path) -> Result<u8> {
    // Two sessions at once, in two worktrees too, would each push a main the
    // other just moved.
    let Some(_lock) = Lock::wait(&git::shared(root)?.join("shared-ci-queue.lock"))? else {
        return Ok(130);
    };
    let entries = read(settings, root)?;
    let green: Vec<&Entry> = entries
        .iter()
        .filter(|entry| entry.state == State::Green)
        .collect();
    if green.is_empty() {
        said(&entries);
        return Ok(0);
    }
    for entry in &green {
        let binary = env::current_exe().context("this binary's path not read")?;
        let ran = steps::run(
            steps::command(binary)
                .args(["merge", &entry.hash, &entry.branch, settings.main])
                .current_dir(root),
            None,
        )?;
        if matches!(ran, Outcome::Stopped) || steps::stopped() {
            return Ok(130);
        }
    }
    println!();
    let left = read(settings, root)?;
    said(&left);
    // One a merge before it made clash is said in the list; one still green
    // and clean was refused for another reason, said by its own merge.
    let refused = left
        .iter()
        .any(|entry| entry.state == State::Green && green.iter().any(|one| one.full == entry.full));
    Ok(u8::from(refused))
}

/// Main merged into the branch checked out here.
fn main_taken(settings: &Settings, root: &Path) -> Result<u8> {
    let branch = git(root, &["branch", "--show-current"])?;
    if !git::is_task_branch(&branch) {
        eprintln!("shared-ci queue: no task's branch checked out here, main not taken");
        return Ok(1);
    }
    git(root, &["fetch", "-q", settings.remote, settings.main])?;
    let main = format!("refs/remotes/{}/{}", settings.remote, settings.main);
    let message = format!("Merge branch '{}' into {branch}", settings.main);
    let by_rows = rows::merging(&lock::ci_dir(root), rows::On::Branch)?;
    let mut merging: Vec<&str> = by_rows.iter().map(String::as_str).collect();
    merging.extend(["merge", "-q", "--no-edit", "-m", &message, &main]);
    let Err(error) = git(root, &merging) else {
        println!("shared-ci queue: {branch} holds {} now", settings.main);
        return Ok(0);
    };
    let clashing = git(root, &["diff", "--name-only", "--diff-filter=U"])?;
    if clashing.is_empty() {
        return Err(error);
    }
    eprintln!(
        "shared-ci queue: solve these, git add them, git commit: {}",
        clashing.lines().collect::<Vec<_>>().join(", ")
    );
    if clashing.lines().any(|file| file == rows::LIST)
        && let Some(rows) = rows::said_in(&format!("{error:#}"))
    {
        eprintln!("  {rows}");
    }
    Ok(1)
}

/// Main's verdict printed, then every branch it does not hold, oldest
/// first, as they stand now.
fn read(settings: &Settings, root: &Path) -> Result<Vec<Entry>> {
    let remote = settings.remote;
    git(root, &["fetch", "-q", "--prune", remote])
        .with_context(|| format!("{remote} not fetched"))?;
    let runs = notes::runs(settings)?;
    notes::fetched(root, &runs).with_context(|| format!("no verdicts fetched from {runs}"))?;
    match notes::lanes_lock(root)? {
        Some(_lock) => notes::lanes_fetched(root, remote).ok(),
        None => bail!(STOPPED),
    };
    let main = git::full_hash(root, &format!("refs/remotes/{remote}/{}", settings.main))?;

    let there = match settings.run_origin {
        Some(origin) => Some((
            origin,
            git(root, &["ls-remote", "--heads", origin])
                .with_context(|| format!("{origin} not read"))?,
        )),
        None => None,
    };
    let mut entries = Vec::new();
    for (full, branch) in git::task_tips(root, remote, &main)? {
        entries.push(Entry {
            hash: git::short(root, &full)?,
            full,
            branch,
            state: State::Waiting(String::new()),
        });
    }
    let at_main = git::short(root, &main)?;
    let mut hashes = vec![at_main.as_str()];
    hashes.extend(entries.iter().map(|entry| entry.hash.as_str()));
    let kept = Kept::read(settings, &runs, &hashes)?;
    println!(
        "{at_main} {}: {}",
        settings.main,
        main_verdict(root, &kept, &main, &at_main)
    );
    for entry in &mut entries {
        entry.state = match &there {
            Some((origin, heads)) if !is_at(heads, entry) => State::NotThere(origin),
            _ => stands(settings, root, &kept, entry),
        };
    }
    judged(root, &main, &mut entries)?;
    Ok(entries)
}

/// Whether `git ls-remote`'s heads have the branch at its hash.
fn is_at(heads: &str, entry: &Entry) -> bool {
    let line = format!("{}\trefs/heads/{}", entry.full, entry.branch);
    heads.lines().any(|head| head == line)
}

/// Main's own verdict, a red one's lines too; its own run where the watcher
/// has it on or, with none or one waiting, could not start it.
fn main_verdict(root: &Path, kept: &Kept, main: &str, hash: &str) -> String {
    let tested = green::tested(root, main);
    let verdict = notes::verdict_of(root, &tested);
    let mark = Mark::of(&verdict);
    let own_run = kept.running(hash).or_else(|| {
        matches!(mark, None | Some(Mark::Waiting))
            .then(|| kept.start_failed(hash, &notes::key(hash, None)))
            .flatten()
    });
    if let Some(state) = own_run {
        return state.to_string();
    }
    match mark {
        // No mark, and no branch's tip whose files it has.
        None if tested == main && git::full_hash(root, &format!("{main}^2")).is_ok() => {
            "not run as it is: its last merge met commits its branch did not have".to_owned()
        }
        None => "not run".to_owned(),
        Some(Mark::Red) => [verdict]
            .into_iter()
            .chain(red_lines(root, &tested))
            .collect::<Vec<_>>()
            .join("\n  "),
        Some(_) => verdict,
    }
}

/// The red lines of a hash's mark, from their run's name on.
fn red_lines(root: &Path, hash: &str) -> Vec<String> {
    notes::lines_of(root, hash)
        .into_iter()
        .filter(|line| notes::field(line, 7) == "red:")
        .map(|line| {
            line.split_whitespace()
                .skip(4)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

/// What the watcher keeps in the run Mac's checkout.
#[derive(Default)]
struct Kept {
    /// The key of the run it has on.
    started: String,
    /// The keys it tried.
    tried: Vec<String>,
    /// The last line of a hash's output.
    last: Vec<(String, String)>,
}

impl Kept {
    fn read(settings: &Settings, runs: &notes::Runs, hashes: &[&str]) -> Result<Self> {
        let line = format!(
            "cd {}/target/ci 2>/dev/null || exit 0; sed 's/^/started /' watch-started.txt 2>/dev/null; sed 's/^/tried /' watch-tried.txt 2>/dev/null; for hash in {}; do [ -f watch-$hash.txt ] && echo \"last $hash $(grep . watch-$hash.txt | tail -n 1)\"; done; true",
            log::quoted(settings.run_repo),
            hashes.join(" ")
        );
        let said = steps::must(&mut runs.shell(&line))
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("the watcher's files not read from {runs}"))?;
        let mut kept = Self::default();
        for line in said.lines() {
            match line.split_once(' ') {
                Some(("started", key)) => kept.started = key.to_owned(),
                Some(("tried", key)) => kept.tried.push(key.to_owned()),
                Some(("last", rest)) => {
                    if let Some((hash, said)) = rest.split_once(' ') {
                        kept.last.push((hash.to_owned(), said.to_owned()));
                    }
                }
                _ => {}
            }
        }
        Ok(kept)
    }

    fn has_tried(&self, key: &str) -> bool {
        self.tried.iter().any(|tried| tried == key)
    }

    /// The last line of a hash's output.
    fn last_of(&self, hash: &str) -> Option<&str> {
        self.last
            .iter()
            .find(|(of, _)| of == hash)
            .map(|(_, said)| said.as_str())
    }

    /// The hash's run the watcher has on, waiting for its turn or testing.
    fn running(&self, hash: &str) -> Option<State> {
        if self.started.split(' ').next() != Some(hash) {
            return None;
        }
        Some(match self.last_of(hash) {
            Some(last) if last.starts_with(turns::WAITING) => {
                State::Waiting(last.trim_start_matches("waiting ").to_owned())
            }
            _ => State::Testing,
        })
    }

    /// Where the start of `key` for `hash` stands, once it left no mark.
    fn start_failed(&self, hash: &str, key: &str) -> Option<State> {
        let why = || self.last_of(hash).unwrap_or("no xtask at it").to_owned();
        if self.has_tried(key) {
            Some(State::NotStarted(why()))
        } else if self.has_tried(&notes::once_more(key)) {
            Some(State::Waiting(format!(
                "it did not start, to be tried once more: {}",
                why()
            )))
        } else {
            None
        }
    }
}

/// Where a branch stands by its own mark and the watcher's files alone.
fn stands(settings: &Settings, root: &Path, kept: &Kept, entry: &Entry) -> State {
    let hash = entry.hash.as_str();
    if let Some(state) = kept.running(hash) {
        return state;
    }
    let for_its_test = || match notes::lane_filter(root, hash) {
        Some(filter) => kept
            .start_failed(hash, &notes::key(hash, Some(&filter)))
            .unwrap_or_else(|| State::Waiting(format!("for its test {filter}"))),
        None => State::Unnamed,
    };
    match Mark::of(&notes::verdict_of(root, hash)) {
        Some(Mark::Green | Mark::Carried) => State::Green,
        Some(Mark::Red) if !notes::red_unnamed(root, hash) => State::Red(red_lines(root, hash)),
        Some(Mark::Red | Mark::Waiting) => for_its_test(),
        None => kept
            .start_failed(hash, &notes::key(hash, None))
            .unwrap_or_else(|| {
                if carry::unnamed(root, settings, &entry.full, hash) {
                    State::Unnamed
                } else {
                    State::Waiting(String::new())
                }
            }),
    }
}

/// Whether `shared`, a commit both branches hold, is `below`'s own, `above`
/// built on it: the branch its own run was of, else the one whose task's
/// number is the lower.
fn is_of(root: &Path, shared: &str, below: &str, above: &str) -> bool {
    let run_of = notes::lines_of(root, shared)
        .first()
        .map(|line| notes::field(line, 4).to_owned());
    match run_of {
        Some(branch) if branch == above => false,
        Some(branch) if branch == below => true,
        _ => match (git::task_of(below), git::task_of(above)) {
            (Some(below), Some(above)) => below <= above,
            _ => true,
        },
    }
}

/// The green ones judged against main and the others: one that holds
/// commits of a branch not green, or whose files clash with main, is not
/// to be merged.
fn judged(root: &Path, main: &str, entries: &mut [Entry]) -> Result<()> {
    let held =
        |commit: &str, by: &str| git(root, &["merge-base", "--is-ancestor", commit, by]).is_ok();
    // A commit no main and no green run holds.
    let untested = |commit: &str| {
        !held(commit, main)
            && !Mark::of(&notes::verdict_of(root, commit)).is_some_and(Mark::is_green)
    };
    let mut states = Vec::new();
    for entry in entries.iter() {
        if entry.state != State::Green {
            states.push(entry.state.clone());
            continue;
        }
        let holds = entries
            .iter()
            .filter(|other| other.state != State::Green)
            .find(|other| {
                // Every one: two branches that both took main have two.
                let bases = git(root, &["merge-base", "--all", &entry.full, &other.full]);
                bases.is_ok_and(|bases| {
                    bases.lines().any(|shared| {
                        shared != entry.full
                            && untested(shared)
                            // The other's whole tip in this one, or its own part.
                            && (shared == other.full
                                || is_of(root, shared, &other.branch, &entry.branch))
                    })
                })
            });
        states.push(match holds {
            Some(other) => State::Holds(other.branch.clone()),
            None => match rows::clash(root, main, &entry.full)? {
                Some(files) => State::Clashes(files),
                None => State::Green,
            },
        });
    }
    for (entry, state) in entries.iter_mut().zip(states) {
        entry.state = state;
    }
    Ok(())
}
