//! The Simulators' pictures: each booted if it is off, the app installed
//! and opened, its picture once the site is there, shut down if this run
//! booted it. simctl has no command to turn a Simulator, so a Simulator
//! gets its upright picture alone, unless the run is asked for its turn
//! (`--turn`): then it waits for a turn by hand and takes a second.

use std::{
    fs,
    io::{BufRead, Write},
    path::Path,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Instant,
};

use crate::{
    lanes::{self, STOPPED, Taken, slug},
    steps,
};

use super::{Run, by_position, size_of, tries};

/// The Simulators, `simctl list devices -j`'s answer.
pub(super) fn listed(run: &Run) -> Result<String, String> {
    let args = ["simctl", "list", "devices", "-j"];
    Ok(run.must("xcrun", &args, "simctl list")?.out)
}

/// Whether the Simulator `udid` (`name`), shutting down, has shut down
/// within three minutes.
fn shut_down(run: &Run, name: &str, udid: &str) -> Result<bool, String> {
    for _ in 0..lanes::BOOT_WITHIN.as_secs() / 2 {
        let now = lanes::simulators(&listed(run)?, name);
        if now
            .iter()
            .any(|found| found.udid == udid && found.state == "Shutdown")
        {
            return Ok(true);
        }
        run.pause(2)?;
    }
    Ok(false)
}

/// The main frame's finished loads in WebKit's log.
pub(super) fn main_frame_loads(log: &str) -> usize {
    log.lines()
        .filter(|line| {
            line.find("didFinishLoadForFrame")
                .is_some_and(|at| line[at..].contains("isMainFrame=1"))
        })
        .count()
}

/// The device's own screens, by their names: `primary`, and a foldable's
/// `primary-1`; never the TV-out, wireless or resizable ones simctl also
/// lists, whose picture never comes.
pub(super) fn primary_screens(enumerated: &str) -> Vec<String> {
    enumerated
        .lines()
        .filter(|line| line.contains("Device Name: primary"))
        .filter_map(|line| line.split_whitespace().nth(2).map(str::to_owned))
        .collect()
}

/// Waits until a WebKit webview has finished the site after the start page
/// and stopped there: WebKit's log, the main frame's loads since `since`,
/// two at least and none more for 6 s. A device that has not yet passed
/// Cloudflare's challenge loads it in between, so two alone are not the
/// site. The log a Simulator's (`prefix`, `xcrun simctl spawn <udid>`) or
/// this Mac's, `narrow`ed to the app's own process.
pub(super) fn site_on_webkit(
    run: &Run,
    device: &str,
    since: &str,
    narrow: &str,
    prefix: &[&str],
) -> Result<(), String> {
    let predicate =
        format!("subsystem == \"com.apple.WebKit\" AND category == \"Loading\"{narrow}");
    let (program, mut args) = match prefix.split_first() {
        Some((program, rest)) => (*program, [rest, &["log"]].concat()),
        None => ("log", Vec::new()),
    };
    args.extend_from_slice(&[
        "show",
        "--start",
        since,
        "--style",
        "compact",
        "--predicate",
        &predicate,
    ]);
    let (mut last, mut still) = (0, 0);
    for _ in tries(run.wait, Instant::now(), 3) {
        let loads = main_frame_loads(&run.run(program, &args)?.out);
        if loads >= 2 && loads == last {
            still += 1;
            if still >= 2 {
                return Ok(());
            }
        } else {
            still = 0;
        }
        last = loads;
        run.pause(3)?;
    }
    println!(
        "   {device}: the site not seen within {}s, photographed as it is",
        run.wait
    );
    Ok(())
}

/// A Simulator's pictures, one a screen it has, a dark one dropped: a
/// foldable has two, and after a cold boot it stands folded, its inner
/// screen black, the one simctl takes by default. A dark screen's picture
/// is under a twentieth of a byte a pixel. One lit screen keeps the
/// device's name; several each get their width too.
fn shoot(run: &Run, udid: &str, at: &str) -> Result<(), String> {
    let screens = primary_screens(&run.run("xcrun", &["simctl", "io", udid, "enumerate"])?.out);
    if screens.len() < 2 {
        let shot = format!("{at}-shot.png");
        run.must(
            "xcrun",
            &["simctl", "io", udid, "screenshot", &shot],
            "simctl screenshot",
        )?;
        return by_position(&shot, at);
    }
    let mut lit = Vec::new();
    for screen in screens {
        let shot = format!("{at}-shot-{screen}.png");
        let display = format!("--display={screen}");
        if !run
            .run(
                "xcrun",
                &["simctl", "io", udid, "screenshot", &display, &shot],
            )?
            .ok
        {
            continue;
        }
        let (width, height) = size_of(Path::new(&shot))?;
        let bytes = fs::metadata(&shot).map_or(0, |meta| meta.len());
        if bytes < u64::from(width) * u64::from(height) / 20 {
            let _ = fs::remove_file(&shot);
        } else {
            lit.push(shot);
        }
    }
    match lit.as_slice() {
        [] => Err(format!("no lit screen photographed: {at}")),
        [one] => by_position(one, at),
        several => several.iter().try_for_each(|shot| {
            let (width, _) = size_of(Path::new(shot))?;
            by_position(shot, &format!("{at}-{width}"))
        }),
    }
}

/// Enter waited for, read on a thread of its own so a stop ends the wait.
fn turned_by_hand(name: &str) -> Result<(), String> {
    print!("   Turn the {name} a quarter (⌘← in DeviceHub), then press Enter: ");
    let _ = std::io::stdout().flush();
    let (said, heard) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        let _ = std::io::stdin().lock().read_line(&mut line);
        let _ = said.send(());
    });
    loop {
        match heard.recv_timeout(steps::TICK) {
            Err(RecvTimeoutError::Timeout) if steps::stopped() => return Err(STOPPED.to_owned()),
            Err(RecvTimeoutError::Timeout) => {}
            _ => return Ok(()),
        }
    }
}

/// The app installed on the Simulator `udid` and opened, the site waited
/// for (opened once more where the app is gone by then), its pictures.
fn photographed(run: &Run, name: &str, udid: &str, app: &Path) -> Result<(), String> {
    let at = run.out.join(slug(name)).display().to_string();
    let bundle = app.display().to_string();
    lanes::installed(
        || run.run("xcrun", &["simctl", "install", udid, &bundle]),
        |last| format!("the app would not install on the {name}: {last}"),
    )?;
    let spawn = ["xcrun", "simctl", "spawn", udid];
    let mut opened = 0;
    loop {
        opened += 1;
        run.run("xcrun", &["simctl", "terminate", udid, &run.app_id])?;
        let since = run.now()?;
        run.must(
            "xcrun",
            &["simctl", "launch", udid, &run.app_id],
            &format!("the app would not open on the {name}"),
        )?;
        site_on_webkit(run, name, &since, "", &spawn)?;
        let listed = run.run("xcrun", &["simctl", "spawn", udid, "launchctl", "list"])?;
        if lanes::ios_running(&listed.out, &run.app_id) {
            break;
        }
        if opened == 2 {
            return Err(format!("{name}: the app was gone by its picture twice"));
        }
        println!("   {name}: the app was gone by its picture, opened again");
    }
    shoot(run, udid, &at)?;
    if run.turn {
        turned_by_hand(name)?;
        run.pause(3)?;
        shoot(run, udid, &at)?;
    }
    Ok(())
}

/// One Simulator: booted if off (a moment then for its home screen to
/// settle; one shutting down waited for first), one found up or booting
/// waited for its boot and left as it is; the app's pictures; shut down if
/// this run booted it, the app quit a moment before.
pub(super) fn on_simulator(run: &Run, name: &str, app: &Path) -> Result<(), String> {
    let Some(found) = lanes::newest_simulator(&listed(run)?, name) else {
        println!("== {name}: not on this Mac, skipped");
        return Ok(());
    };
    println!("== {name}");
    let udid = found.udid;
    let off = match found.state.as_str() {
        "Shutdown" => true,
        "Shutting Down" => {
            if !shut_down(run, name, &udid)? {
                println!("   {name}: did not shut down in three minutes, skipped");
                return Ok(());
            }
            true
        }
        _ => false,
    };
    let taken = if !off {
        if !lanes::simulator_bootstatus(&run.work, &udid)?.ok {
            println!("   {name}: did not finish booting in three minutes, skipped");
            return Ok(());
        }
        Taken::Borrowed(udid)
    } else {
        match lanes::boot_simulator_id(&run.work, name, &udid) {
            Ok(booted) => {
                let taken = Taken::Booted(booted);
                run.pause(5)?;
                taken
            }
            Err(said) if said == STOPPED => return Err(said),
            Err(said) => {
                println!("   {name}: {said}, skipped");
                return Ok(());
            }
        }
    };
    let pictures = photographed(run, name, taken.id(), app);
    if taken.owned() {
        // Its home screen aborted when shut down with the app still open.
        let _ = run.run("xcrun", &["simctl", "terminate", taken.id(), &run.app_id]);
        let _ = run.pause(2);
    }
    drop(taken);
    pictures
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_main_frames_finished_loads_are_counted() {
        let log = "a WebFrameLoaderClient::didFinishLoadForFrame: frameID=1, isMainFrame=1\n\
                   b didFinishLoadForFrame: frameID=2, isMainFrame=0\n\
                   c isMainFrame=1 before didFinishLoadForFrame\n\
                   d didFinishLoadForFrame isMainFrame=1\n";
        assert_eq!(main_frame_loads(log), 2);
    }

    #[test]
    fn a_simulators_own_screens_are_its_primary_ones() {
        let enumerated = "Port:\n   Display class: 0\n   Device Name: primary\n\
                          Port:\n   Device Name: primary-1\n\
                          Port:\n   Device Name: tv-out\n";
        assert_eq!(primary_screens(enumerated), ["primary", "primary-1"]);
    }
}
