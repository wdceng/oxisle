//! A bar: its families one after another, a family's lanes side by side,
//! each this binary's `lane` with its output in its `run.txt`, started
//! apart (a device's lane a gap, a browser's a stagger), each boot said as
//! soon as it is known; then each lane's summary. A TERM or a Ctrl-C stops
//! every lane it started. The full run: a Mac's rounds, each a bar, each
//! lane's line to the results log.

use std::{
    collections::BTreeSet,
    fs::{self, File},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process};

use crate::{
    Lanes, Settings, Site, log, nextest, running, site, steps,
    there::{self, By},
    turns,
};

use super::{claim, devices, lane, summary, table};

/// The gaps after each device's lane, and after a browser's, on the big
/// M1 (a boot there takes about twice as long) and on any other Mac.
const BIG_GAPS: (&str, u64) = ("20 30 40 40 40", 5);
const GAPS: (&str, u64) = ("10 15 20 20 20", 3);

/// Whether `word` names one of the project's bars.
pub fn is_bar(lanes: &Lanes, word: &str) -> bool {
    lanes.bars.iter().any(|(name, _)| *name == word)
}

/// A variable's value, empty where it has none.
fn variable(name: &str) -> String {
    table::given(name, "")
}

/// The 64 GB M1 Max: an M1 with 48 GB or more.
fn big_m1() -> bool {
    let memory = steps::command("sysctl")
        .args(["-n", "hw.memsize"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|said| String::from_utf8_lossy(&said.stdout).trim().to_owned())
        .unwrap_or_default()
        .parse::<u64>()
        .unwrap_or(0);
    log::mac_of() == "M1" && memory / 1_073_741_824 >= 48
}

/// Families as owned names.
fn owned(families: &[&[&str]]) -> Vec<Vec<String>> {
    families
        .iter()
        .map(|family| family.iter().map(|lane| (*lane).to_owned()).collect())
        .collect()
}

/// The bar's families: E2E_LANES's lanes as one, or E2E_MAC's half (m1,
/// m5), or on the big M1 its lanes all at once, else its own.
fn families(lanes: &Lanes, bar: &str, big: bool) -> Result<Vec<Vec<String>>, String> {
    let named = variable("E2E_LANES");
    let mac = variable("E2E_MAC");
    if !mac.is_empty() {
        if mac != "m1" && mac != "m5" {
            return Err(format!("E2E_MAC={mac}: m1 or m5"));
        }
        let half = lanes
            .halves
            .iter()
            .find(|(name, of, _)| *name == bar && *of == mac);
        return match half {
            Some((_, _, families)) if named.is_empty() => Ok(owned(families)),
            _ => Err(format!(
                "E2E_MAC takes a bar with a half alone, without E2E_LANES, not {bar}"
            )),
        };
    }
    if !named.is_empty() {
        let family: Vec<String> = named.split_whitespace().map(str::to_owned).collect();
        if family.is_empty() {
            return Err("E2E_LANES names no lane".to_owned());
        }
        for lane in &family {
            table::named(lanes, lane)?;
        }
        return Ok(vec![family]);
    }
    if big && let Some((_, families)) = lanes.big_mac.iter().find(|(name, _)| *name == bar) {
        return Ok(owned(families));
    }
    lanes
        .bars
        .iter()
        .find(|(name, _)| *name == bar)
        .map(|(_, families)| owned(families))
        .ok_or_else(|| format!("unknown bar: {bar}"))
}

/// The gaps after each device's lane in turn, and after a browser's, in
/// seconds: E2E_DEVICE_GAPS and E2E_STAGGER, or the Mac's own.
fn gaps(big: bool) -> (Vec<u64>, u64) {
    let (devices, stagger) = if big { BIG_GAPS } else { GAPS };
    let given = variable("E2E_DEVICE_GAPS");
    let devices = if given.is_empty() { devices } else { &given };
    let stagger = variable("E2E_STAGGER").parse().unwrap_or(stagger);
    (
        devices
            .split_whitespace()
            .filter_map(|gap| gap.parse().ok())
            .collect(),
        stagger,
    )
}

/// The lines around each "panicked" in a lane's output, as `grep -A2`
/// shows them, the backtrace's hint left out, each cut at 400 characters.
fn panicked(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut shown = BTreeSet::new();
    for (at, line) in lines.iter().enumerate() {
        if line.contains("panicked") {
            shown.extend(at..(at + 3).min(lines.len()));
        }
    }
    shown
        .into_iter()
        .map(|at| lines[at])
        .filter(|line| !line.starts_with("--") && !line.contains("RUST_BACKTRACE"))
        .map(|line| line.chars().take(400).collect())
        .collect()
}

/// A lane's word on its boot: its boot.txt's line, or, where it ended
/// without one, its refusal in its run.txt.
fn boot_word(dir: &Path, lane: &str, ended: bool) -> Option<String> {
    let boot = nextest::read(&dir.join("boot.txt"));
    if let Some(line) = boot.lines().next() {
        return Some(line.to_owned());
    }
    ended.then(|| {
        let run = nextest::read(&dir.join("run.txt"));
        let why = run
            .lines()
            .find_map(|line| line.strip_prefix("shared-ci lane: "))
            .unwrap_or("see its run.txt");
        format!("did not boot {lane}: {why}")
    })
}

/// A family's lanes as they run; one still running when dropped is stopped,
/// however the bar ends.
#[derive(Default)]
struct Started(Vec<Running>);

/// A lane of the bar: its folder under target/e2e, its process, and once it
/// has ended whether it passed.
struct Running {
    folder: String,
    child: Child,
    passed: Option<bool>,
}

impl Drop for Started {
    /// Each lane still running sent a TERM (resumed first: a test may have
    /// left it paused), then given the time its own stop takes.
    fn drop(&mut self) {
        self.0.retain(|lane| lane.passed.is_none());
        for lane in &self.0 {
            if let Some(pid) = i32::try_from(lane.child.id()).ok().and_then(Pid::from_raw) {
                let _ = kill_process(pid, Signal::CONT);
            }
            steps::term(lane.child.id());
        }
        let end = Instant::now() + steps::LANE_GRACE;
        for Running { child, .. } in &mut self.0 {
            while matches!(child.try_wait(), Ok(None)) && Instant::now() < end {
                thread::sleep(steps::TICK);
            }
            if matches!(child.try_wait(), Ok(None)) {
                let _ = steps::stop(child);
            }
        }
    }
}

/// A family's lanes side by side, given the names already `held`: whether
/// every one passed.
fn family(
    root: &Path,
    lanes: &Lanes,
    names: &[String],
    given: &[String],
    gaps: &(Vec<u64>, u64),
    held: &[String],
) -> Result<bool, String> {
    let this = std::env::current_exe().map_err(|error| format!("this binary: {error}"))?;
    let e2e = root.join(site::TARGET);
    let mut started = Started::default();
    let mut told = BTreeSet::new();
    let tell = |started: &mut Started, told: &mut BTreeSet<String>| {
        for lane in &mut started.0 {
            if lane.passed.is_none()
                && let Ok(Some(status)) = lane.child.try_wait()
            {
                lane.passed = Some(status.success());
            }
            if !told.contains(&lane.folder)
                && let Some(word) =
                    boot_word(&e2e.join(&lane.folder), &lane.folder, lane.passed.is_some())
            {
                println!("== {word}");
                told.insert(lane.folder.clone());
            }
        }
    };
    let mut device = 0;
    for (at, name) in names.iter().enumerate() {
        let folder = lane::folder_of(lanes, name);
        let dir = e2e.join(&folder);
        fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        for kept in ["boot.txt", "nextest.txt"] {
            let _ = fs::remove_file(dir.join(kept));
        }
        let out = File::create(dir.join("run.txt")).map_err(|error| error.to_string())?;
        let err = out.try_clone().map_err(|error| error.to_string())?;
        let child = steps::command(&this)
            .arg("lane")
            .arg(name)
            .args(given)
            .env("E2E_BUILT", "1")
            .env("E2E_HELD", held.join(" "))
            .env_remove("E2E_MAC")
            .env_remove("E2E_LANES")
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            .process_group(0)
            .spawn()
            .map_err(|error| format!("lane {name}: {error}"))?;
        started.0.push(Running {
            folder,
            child,
            passed: None,
        });
        if at + 1 < names.len() {
            let gap = if table::device(lanes, name).is_some() {
                device += 1;
                gaps.0.get(device - 1).copied().unwrap_or(20)
            } else {
                gaps.1
            };
            let end = Instant::now() + Duration::from_secs(gap);
            while Instant::now() < end {
                if steps::stopped() {
                    return Err(devices::STOPPED.to_owned());
                }
                tell(&mut started, &mut told);
                thread::sleep(Duration::from_millis(200));
            }
        }
    }
    while started.0.iter().any(|lane| lane.passed.is_none()) {
        if steps::stopped() {
            return Err(devices::STOPPED.to_owned());
        }
        tell(&mut started, &mut told);
        thread::sleep(Duration::from_millis(200));
    }
    tell(&mut started, &mut told);
    Ok(started.0.iter().all(|lane| lane.passed == Some(true)))
}

/// The bar `bar` with nextest's `given` arguments: built once, its families
/// in turn, then each lane's summary; 1 where any lane failed. Its name
/// held to its end, its build and the gaps between its families too.
pub fn run(
    root: &Path,
    (lanes, site): (&Lanes, &Site),
    bar: &str,
    given: &[String],
) -> Result<u8, String> {
    steps::watch_signals().map_err(|error| format!("{error:#}"))?;
    let big = big_m1();
    let families = families(lanes, bar, big)?;
    let gaps = gaps(big);
    if running::running(root, &[]).iter().any(|name| name == bar) {
        return Err(format!(
            "another {bar} runs in this repo: start this one after it, or its lanes by their own names"
        ));
    }
    let _held = running::take(root, bar, std::process::id())?;
    running::still_at(root)?;
    let mut held = running::held_here();
    held.push(bar.to_owned());
    let _turns = turns::both(root, bar)?;
    // A lane of its own running already keeps its folder: the bar's would
    // only be refused, that one's output lost under it. Asked once the turns
    // came, so one started meanwhile is seen.
    let mut busy = running::running(root, &held);
    busy.retain(|name| families.iter().flatten().any(|lane| lane == name));
    if !busy.is_empty() {
        return Err(running::refusal(&busy));
    }
    site::build(root, site, &[bar.to_owned()])?;
    let mut passed = true;
    for names in &families {
        passed &= family(root, lanes, names, given, &gaps, &held)?;
    }
    println!();
    let e2e = root.join(site::TARGET);
    for lane in families.iter().flatten() {
        let folder = lane::folder_of(lanes, lane);
        print!("{}", lane_summary(&e2e.join(&folder), &folder));
    }
    Ok(u8::from(!passed))
}

/// A lane's summary from its folder's files, a bar's for each lane and
/// `lane-summary`'s: its tests', or the word it did not run; then the
/// panics its run.txt shows.
pub fn lane_summary(dir: &Path, lane: &str) -> String {
    let output = nextest::read(&dir.join("nextest.txt"));
    let mut said = if nextest::counts(&output).is_some() {
        summary::said(dir, lane, &output)
    } else {
        let why = boot_word(dir, lane, true).unwrap_or_default();
        format!("== {lane}: did not run, {why}\n")
    };
    for line in panicked(&nextest::read(&dir.join("run.txt"))) {
        said.push_str(&line);
        said.push('\n');
    }
    said
}

/// The full run's half on `mac` started on that Mac (its ssh host), in the
/// project's repo there at `hash` (fetched from its origin where missing),
/// npm's packages installed first where the project has npm, apart from
/// this terminal (`full` keeps the Mac awake); its output in `/tmp/<name>-full-<mac>.txt`
/// there. Refused where a run holds a lock in the repo there. The run alone
/// in the background, in parentheses, its input none: a bare `&` keeps
/// ssh's output open until the run ends.
pub fn started(settings: &Settings, mac: &str, hash: &str) -> Result<(), String> {
    if hash.len() < 7 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("{hash} is no commit's hash"));
    }
    let host = mac;
    let repo = there::repo_on(settings.run_origin, settings.name, mac)?;
    let out = format!("/tmp/{}-full-{mac}.txt", settings.name);
    let npm = if settings.npm {
        "zsh -lc 'npm ci --no-audit --no-fund' && "
    } else {
        ""
    };
    let remote = format!(
        "{} && {npm}(nohup zsh -lc '{}' > {out} 2>&1 < /dev/null &)",
        there::checkout(&repo, hash, By::Origin, None),
        running::at(hash, &format!("cargo xtask full {mac}")),
    );
    steps::on_host(host, &remote)?;
    println!("shared-ci full: {mac}'s half started on {host} at {hash}, its output {host}:{out}");
    Ok(())
}

/// The full run's half on `mac`: its rounds in turn, each a bar shown as
/// it runs, each lane's line and the round's to the results log; the Mac's
/// Safari quit first on `m1` where no lane drives it, of any repo. The name
/// `full` held to its end, between its rounds too.
pub fn full(root: &Path, lanes: &Lanes, mac: &str) -> Result<u8, String> {
    let rounds = lanes
        .full
        .iter()
        .find(|(of, _)| *of == mac)
        .map(|(_, rounds)| *rounds)
        .ok_or_else(|| format!("no full run on {mac} in this project's settings (full)"))?;
    steps::watch_signals().map_err(|error| format!("{error:#}"))?;
    let _awake = steps::kept_awake();
    let this = std::env::current_exe().map_err(|error| format!("this binary: {error}"))?;
    let _held = running::take(root, "full", std::process::id())?;
    running::still_at(root)?;
    let mut held = running::held_here();
    held.push("full".to_owned());
    let _turns = turns::both(root, "full")?;
    if mac == "m1" {
        for app in ["Safari", "Safari Technology Preview"] {
            // Claimed while it is quit; one a lane drives is left alone.
            if let Ok(_claim) = claim::take_app(app, &claim::holder(root, "full"))
                && steps::quiet("pgrep", &["-xq", app])
            {
                steps::quiet("osascript", &["-e", &format!("quit app \"{app}\"")]);
            }
        }
    }
    let line = |run: &str, verdict: &str, words: &str| {
        let _ = steps::command(&this)
            .args(["line", run, verdict, words])
            .current_dir(root)
            .stdin(Stdio::null())
            .status();
    };
    let mut red = false;
    for (at, (bar, half)) in rounds.iter().enumerate() {
        let name = format!("{} {bar}", at + 1);
        let out = root
            .join(site::TARGET)
            .join(format!("full-{mac}-{}.txt", at + 1));
        let mut command = steps::command(&this);
        turns::given(&mut command)
            .args(["lane", bar])
            .env("E2E_HELD", held.join(" "))
            .current_dir(root);
        if *half {
            command.env("E2E_MAC", mac);
        } else {
            command.env_remove("E2E_MAC");
        }
        let code = lane::tee(command, &out, steps::run_lane)?;
        let output = nextest::read(&out);
        let judged = nextest::lanes_judged(&output, root);
        let mut green = code == 0 && !judged.is_empty();
        for lane in &judged {
            green &= lane.verdict == log::Verdict::Green;
            line(&lane.lane, lane.verdict.as_str(), &lane.words);
        }
        let words = if judged.is_empty() {
            format!("{name}, no lane ran, exit {code}")
        } else {
            format!("{name}, exit {code}")
        };
        line("round", if green { "green" } else { "red" }, &words);
        red |= !green;
    }
    line("full", "done", &format!("{mac}'s half"));
    Ok(u8::from(red))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_shown_with_the_two_lines_after_it() {
        let text =
            "a\nthread 'x' panicked at t.rs:1:\n  why\nnote: run with `RUST_BACKTRACE=1`\nb\n";
        assert_eq!(panicked(text), ["thread 'x' panicked at t.rs:1:", "  why"]);
        assert!(panicked("nothing\n").is_empty());
    }
}
