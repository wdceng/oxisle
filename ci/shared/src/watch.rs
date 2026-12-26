//! `watch <revision>`: the runs a push starts, so none is left to a
//! session's memory. Run every 2 minutes by launchd on the run Mac
//! (`src/watch.plist`) in its checkout, by main's own xtask (the
//! hop to `<revision>`, `origin/<main>`).
//!
//! Each pass starts one run, a step of its own, on the oldest tip of a
//! task's branch or the instruction files' that has no verdict (carried
//! from its nearest ancestor's own green run where it changes only the
//! carry paths since, `carry::found`), one waiting
//! for its lane note's filter, or one red for its lane not run alone whose
//! lane note came after; one main does not hold, and this watcher never
//! started (`target/ci/watch-tried.txt`, by hash, and by its lane note too
//! where it waits or is red, so a start that fails, its mark left as it
//! was, is tried once more and not every pass). A browser change that came with no lane
//! note is held, said once, till `push` names its test. A tip with no
//! xtask is said once, never started; a run that ends
//! but 0, 1 or 130 (its xtask did not build or start) gets one red `run`
//! line from here. None while a run holds the checkout's lock or a lane, a
//! bar, the scan or the pictures work in it, none on
//! battery where the settings wait for power, none on another Mac. A pass
//! that starts no run audits main's advisories, once a day. It never
//! merges. Exits 1 where origin is not fetched, 2 on a wrong call, 130
//! stopped.
//!
//! Where it starts no branch, main's own tip is run once if no run saw its
//! files, two merges in a row, or one by hand left it waiting for its
//! branches' tests, and a main before it is green (`main_again`).

use std::{
    env,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::Write,
    path::Path,
};

use anyhow::{Context, Result};

use crate::{
    Battery, Settings, advisories, carry,
    git::{self, git},
    green,
    hop::{self, Hop},
    lock::{self, Lock},
    log, main_again,
    notes::{self, Mark},
    running,
    steps::{self, Outcome},
};

const USAGE: &str =
    "usage: cargo xtask watch <the revision its settings come from>, from the run Mac's checkout";

/// Why the watcher carries a run, in the run's line.
const CARRIED_WHY: &str = "only the carry paths changed (the watcher)";

/// The keys of the starts it tried, and of the run it has on (`target/ci`).
const TRIED: &str = "watch-tried.txt";
const STARTED: &str = "watch-started.txt";

/// The word `watch`: hopped to the revision's own xtask, then one pass.
pub fn watch(settings: &Settings, args: &[OsString]) -> Result<u8> {
    if args.len() != 2 || args[1].is_empty() {
        eprintln!("{USAGE}");
        return Ok(2);
    }
    let root = match git::root_for("watch") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    match hop::to(&root, args) {
        Ok(Hop::Here) => pass(settings, &root),
        Ok(Hop::Stopped) => Ok(130),
        Err(error) => {
            eprintln!("shared-ci watch: {error:#}");
            Ok(2)
        }
    }
}

/// One pass: a run started, else main's daily audit.
fn pass(settings: &Settings, root: &Path) -> Result<u8> {
    let mac = log::mac_of();
    if mac != settings.run_mac {
        println!(
            "{} on {mac}, the runs are on {}: nothing started",
            log::stamp()?,
            settings.run_mac
        );
        return Ok(0);
    }
    if settings.battery == Battery::Wait && on_battery() {
        println!(
            "{} on battery: nothing started, waiting for power",
            log::stamp()?
        );
        return Ok(0);
    }
    let ci = lock::ci_dir(root);
    fs::create_dir_all(&ci).with_context(|| format!("{} not made", ci.display()))?;
    // A live run holds the lock: the next pass looks again.
    if Lock::is_held(&lock::run_lock(root))? {
        return Ok(0);
    }
    // Nor under a lane, whose tree a run would move.
    let beside = running::on_the_tree(root);
    if !beside.is_empty() {
        println!(
            "{} {} runs in this checkout, nothing started",
            log::stamp()?,
            beside.join(" ")
        );
        return Ok(0);
    }
    if git(root, &["fetch", "-q", "--prune", "origin"]).is_err() {
        eprintln!("shared-ci watch: origin not fetched");
        return Ok(1);
    }
    notes::lanes_fetched(root, "origin").ok();
    let main = format!("origin/{}", settings.main);

    let tried_at = ci.join(TRIED);
    // No run is on (its lock is free), so a key still here is of one that
    // never ended, a watcher killed or a Mac gone dark: no try either.
    let started_at = ci.join(STARTED);
    if let Ok(started) = fs::read_to_string(&started_at) {
        forget(&tried_at, started.trim_end_matches('\n'))?;
        fs::remove_file(&started_at)
            .with_context(|| format!("{} not removed", started_at.display()))?;
    }
    let tried = fs::read_to_string(&tried_at).unwrap_or_default();
    for (full, branch) in &git::task_tips(root, "origin", &main)? {
        let hash = git::short(root, full)?;
        let verdict = notes::verdict_of(root, &hash);
        let named = notes::lane_filter(root, &hash);
        let key = match (Mark::of(&verdict), named) {
            (None, _) if verdict.is_empty() => notes::key(&hash, None),
            // Keyed by its lane note too: a hand run of another filter can
            // leave waiting a hash this watcher already ran red.
            (Some(Mark::Waiting), Some(filter)) => notes::key(&hash, Some(&filter)),
            (Some(Mark::Red), Some(filter)) if notes::lane_note_came(root, &hash) => {
                notes::key(&hash, Some(&filter))
            }
            _ => continue,
        };
        let has_tried = |key: &str| tried.lines().any(|line| line == key);
        if has_tried(&key) {
            continue;
        }
        if verdict.is_empty() && carry::unnamed(root, settings, full, &hash) {
            let held = format!("{hash}; held");
            if !has_tried(&held) {
                noted(&tried_at, &held)?;
                println!(
                    "{} {hash} {branch}: a browser change, its test not named, held: {}",
                    log::stamp()?,
                    notes::name_its_test(branch)
                );
            }
            continue;
        }
        // A tip never run that changes only the carry paths since a green
        // run of its own ancestor carries that run.
        let carried = || {
            verdict
                .is_empty()
                .then(|| carry::found(root, settings, full, &hash))
                .flatten()
        };
        let tip = Tip {
            full,
            hash: &hash,
            branch,
            key: &key,
        };
        if let Some(code) = started(settings, root, &tried, &tip, carried)? {
            return Ok(code);
        }
    }
    if let Some(code) = main_tested(settings, root, &tried, &main)? {
        return Ok(code);
    }
    daily(settings, root, &main)
}

/// What a pass may start.
struct Tip<'a> {
    full: &'a str,
    hash: &'a str,
    branch: &'a str,
    /// The start's key in the tried list.
    key: &'a str,
}

/// Main's own tip run where no run saw its files, two merges in a row, or
/// one by hand left it waiting. `None` where it has its verdict, was tried,
/// or no main before it is known green.
fn main_tested(settings: &Settings, root: &Path, tried: &str, main: &str) -> Result<Option<u8>> {
    let full = git::full_hash(root, main)?;
    let verdict = notes::verdict_of(root, &green::tested(root, &full));
    // Waiting: run by hand without its branches' tests.
    let waits = Mark::of(&verdict) == Some(Mark::Waiting);
    if !verdict.is_empty() && !waits {
        return Ok(None);
    }
    let hash = git::short(root, &full)?;
    let key = notes::key(&hash, None);
    if tried.lines().any(|line| line == key) {
        return Ok(None);
    }
    let Some(base) = main_again::last_green(root, &full) else {
        return Ok(None);
    };
    let tip = Tip {
        full: &full,
        hash: &hash,
        branch: settings.main,
        key: &key,
    };
    started(settings, root, tried, &tip, || {
        (!waits)
            .then(|| main_again::carried(root, settings, &base, &full, &hash))
            .flatten()
    })
}

/// The tip's run, its key kept in the tried list, `carried` the run it may
/// be carried from: the pass's exit, or `None` where it has no xtask.
fn started(
    settings: &Settings,
    root: &Path,
    tried: &str,
    tip: &Tip,
    carried: impl FnOnce() -> Option<String>,
) -> Result<Option<u8>> {
    let &Tip {
        full,
        hash,
        branch,
        key,
    } = tip;
    let ci = lock::ci_dir(root);
    let tried_at = ci.join(TRIED);
    let started_at = ci.join(STARTED);
    noted(&tried_at, key)?;
    if git(
        root,
        &["cat-file", "-e", &format!("{full}:xtask/Cargo.toml")],
    )
    .is_err()
    {
        println!(
            "{} {hash} {branch}: no xtask at it, not started",
            log::stamp()?
        );
        return Ok(None);
    }
    let carried = carried();
    fs::write(&started_at, format!("{key}\n"))
        .with_context(|| format!("{} not written", started_at.display()))?;
    let before = notes::mark_of(root, hash);
    let mut status = start(settings, root, hash, branch, carried.as_deref())?;
    // A carry the hash's own settings refused leaves it unmarked: a full run.
    if carried.is_some() && status == 1 && notes::verdict_of(root, hash).is_empty() {
        status = start(settings, root, hash, branch, None)?;
    }
    // A stopped run was no try: the next pass starts it again. One that
    // left the mark as it was did not start (npm, a fetch, a tool): once
    // more.
    let once_more = notes::once_more(key);
    if status == 130 {
        forget(&tried_at, key)?;
    } else if notes::mark_of(root, hash) == before && !tried.lines().any(|line| line == once_more) {
        forget(&tried_at, key)?;
        noted(&tried_at, &once_more)?;
    }
    fs::remove_file(&started_at)
        .with_context(|| format!("{} not removed", started_at.display()))?;
    Ok(Some(if steps::stopped() { 130 } else { 0 }))
}

/// The key added to the tried list.
fn noted(tried_at: &Path, key: &str) -> Result<()> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(tried_at)
        .and_then(|mut file| writeln!(file, "{key}"))
        .with_context(|| format!("{} not written", tried_at.display()))
}

/// The key taken out of the tried list.
fn forget(tried_at: &Path, key: &str) -> Result<()> {
    let tried = fs::read_to_string(tried_at).unwrap_or_default();
    let kept: String = tried
        .lines()
        .filter(|line| *line != key)
        .map(|line| format!("{line}\n"))
        .collect();
    fs::write(tried_at, kept).with_context(|| format!("{} not written", tried_at.display()))
}

/// The run at `hash`, by this binary, which hops to the hash's own, carried
/// from `carried` where it is set: its output in `target/ci/watch-<hash>.txt`,
/// its exit code (130 stopped).
fn start(
    settings: &Settings,
    root: &Path,
    hash: &str,
    branch: &str,
    carried: Option<&str>,
) -> Result<u8> {
    match carried {
        Some(from) => println!(
            "{} {hash} {branch}: run started, carried from {from}",
            log::stamp()?
        ),
        None => println!("{} {hash} {branch}: run started", log::stamp()?),
    }
    let kept = format!("target/ci/watch-{hash}.txt");
    let out = File::create(root.join(&kept)).with_context(|| format!("{kept} not made"))?;
    let errors = out.try_clone().context("the output not shared")?;
    let binary = env::current_exe().context("this binary's path not read")?;
    let mut args = vec!["run", hash, branch];
    if let Some(from) = carried {
        args.extend(["--carried-from", from, CARRIED_WHY]);
    }
    let ran = steps::run(
        steps::command(binary)
            .args(args)
            .current_dir(root)
            .stdout(out)
            .stderr(errors),
        None,
    )?;
    let status = match ran {
        Outcome::Stopped => return Ok(130),
        outcome => outcome.code(),
    };
    // A run that never got to its own lines (its xtask did not build or
    // start): its red `run` line here, once.
    if !matches!(status, 0 | 1 | 130) {
        log::line(
            settings,
            hash,
            branch,
            "run",
            log::mac_of(),
            log::Verdict::Red.as_str(),
            &format!("did not run: its xtask refused it, exit {status} ({kept})"),
        )?;
    }
    println!(
        "{} {hash} {branch}: run ended, exit {status}",
        log::stamp()?
    );
    Ok(status)
}

/// No run this pass: main's advisories, the day's first such pass alone,
/// so a quiet main is audited between pushes. Its day written first (a
/// failing audit waits for the next day), main's tip in a worktree of its
/// own, the checkout's tree untouched; a line in the log, no mark.
fn daily(settings: &Settings, root: &Path, main: &str) -> Result<u8> {
    let ci = lock::ci_dir(root);
    let day = log::today()?;
    let daily = ci.join("advisories-day.txt");
    if fs::read_to_string(&daily).unwrap_or_default().trim() == day {
        return Ok(0);
    }
    fs::write(&daily, format!("{day}\n"))
        .with_context(|| format!("{} not written", daily.display()))?;
    let full = git::full_hash(root, main)?;
    let hash = git::short(root, &full)?;
    let tree = ci.join("advisories-main");
    if git::worktree(root, &tree, &full).is_err() {
        println!(
            "{} {hash} {}: no worktree for its advisories",
            log::stamp()?,
            settings.main
        );
        return Ok(0);
    }
    let out = ci.join(format!("advisories-{day}.txt"));
    let judged = advisories::judged(&tree, settings, &out);
    git::worktree_removed(root, &tree);
    let Some((verdict, words)) = judged else {
        return Ok(130);
    };
    log::line(
        settings,
        &hash,
        settings.main,
        "advisories",
        log::mac_of(),
        verdict.as_str(),
        &words,
    )?;
    Ok(0)
}

/// Whether the Mac draws from its battery, as `pmset -g batt` says first.
fn on_battery() -> bool {
    steps::command("pmset")
        .args(["-g", "batt"])
        .output()
        .is_ok_and(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .is_some_and(|line| line.contains("'Battery Power'"))
        })
}
