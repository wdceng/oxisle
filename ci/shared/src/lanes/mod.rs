//! The browser lanes, from the project's `Lanes` settings: what a lane's
//! name stands for, read by the project's runner, shell or Rust.
//!
//!   lane-ports <lane>    its ports: site smtp web driver wda, one line
//!   lane-device <lane>   `simulator <name>`, `emulator <avd> <port>`, or `none`
//!   lane-beside <lane>   exit 0 where it may start beside the lanes running here
//!   lane-driver <lane>   its driver's words, tab-separated, then its binary,
//!                        two lines; refused (1) where a binary or driver is missing
//!   lane <lane> [nextest's arguments]   the lane run, start to end: its
//!                        site, device and driver, the boot test, the tests;
//!                        a bar's name runs its lanes, family by family
//!   lane <lane> --on <host> --at <rev> [nextest's arguments]   the same on
//!                        that Mac at the commit, each lane's line written here
//!   full m1|m5           the Mac's rounds of the full run, to the results log
//!   lane-boot <lane> [<built>]   its device booted (an app lane's app
//!                        `<built>` started over on it), `<id>\t<driver>`
//!                        said, held until a TERM, then shut down (130)
//!   lane-stop <lane> <id>   a device a lane left, shut down
//!   emulator-crashes <folder> <pid>   macOS's crash reports of the emulator
//!                        `pid` since the lane's seed, one line each
//!   lane-summary <lane> [<folder>]   its summary from its folder's files
//!                        (its own, or one named under target/e2e), as a bar says it
//!   fetch-chromedriver <major> <folder>   chromedriver for Chrome's major

mod app;
mod bars;
mod claim;
mod devices;
mod drivers;
mod lane;
mod remote;
mod setup;
mod summary;
mod table;

pub(crate) use app::{built_in_turn, in_build_turn, installed, ios_running};
pub(crate) use claim::{Claim, cache_folder, holder, slug, take as take_claim};
pub(crate) use devices::{
    BOOT_WITHIN, Ran, Taken, Use, adb, adb_after, adb_must, adb_on, avd_exists, avd_serial,
    boot_emulator, boot_simulator_id, emulator_booted, last_lines, listed_devices,
    newest_simulator, package_manager_up, pause, run, simulator_bootstatus, simulators,
};
pub use devices::{STOPPED, android_ndk, android_sdk, files_under};
pub(crate) use drivers::{caches, chromedriver, executable, fetched};
pub(crate) use table::Given;
pub use table::set;

use std::{ffi::OsString, path::Path};

use crate::{Lanes, Settings, git, running, steps, words};

/// The open-files limit raised for this process and all it starts: an adb
/// server a shell at 256 started kept 256, and chromedriver's connections
/// ran out mid-lane (2026-11-24). 65536, else macOS's most a process may
/// have, else as it was.
pub(crate) fn raise_open_files() {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    let limit = getrlimit(Resource::Nofile);
    let per_process = steps::command("sysctl")
        .args(["-n", "kern.maxfilesperproc"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .and_then(|out| {
            String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse::<u64>()
                .ok()
        });
    let ceiling = limit.maximum.unwrap_or(u64::MAX);
    for wanted in std::iter::once(65_536).chain(per_process) {
        let raised = Rlimit {
            current: Some(wanted.min(ceiling)),
            maximum: limit.maximum,
        };
        if limit.current.is_some_and(|now| now >= wanted.min(ceiling))
            || setrlimit(Resource::Nofile, raised).is_ok()
        {
            return;
        }
    }
}

/// A device word's work on its lane's device: refused where the project has
/// no lanes, the lane is unknown or has no device; 130 stopped.
fn with_device(
    settings: &Settings,
    name: &str,
    lane: &str,
    work: impl FnOnce(&Lanes, &table::Named, table::Given) -> Result<(), String>,
) -> u8 {
    let Some(lanes) = settings.lanes else {
        eprintln!("shared-ci {name}: no lanes in this project's settings (lanes)");
        return 1;
    };
    let named = match table::named(&lanes, lane) {
        Ok(named) => named,
        Err(said) => {
            eprintln!("shared-ci {name}: {said}");
            return 2;
        }
    };
    let Some(device) = table::device(&lanes, lane) else {
        eprintln!("shared-ci {name}: no device on lane {lane}");
        return 1;
    };
    if let Err(error) = steps::watch_signals() {
        eprintln!("shared-ci {name}: {error:#}");
        return 1;
    }
    raise_open_files();
    match work(&lanes, &named, device) {
        Ok(()) => 0,
        Err(said) if said == devices::STOPPED || steps::stopped() => 130,
        Err(said) if said.is_empty() => 1,
        Err(said) => {
            eprintln!("shared-ci {name}: {said}");
            1
        }
    }
}

/// The lanes' words; `None` where the word is none of these.
pub fn word(settings: &Settings, args: &[OsString]) -> Option<u8> {
    let texts = words::texts(args).unwrap_or_default();
    let (&name, rest) = texts.split_first()?;
    if name == "fetch-chromedriver" {
        let [major, into] = rest else {
            eprintln!("usage: cargo xtask fetch-chromedriver <major> <folder>");
            return Some(2);
        };
        return Some(u8::from(!drivers::fetch_chromedriver(
            major,
            Path::new(into),
        )));
    }
    if name == "setup" {
        if !rest.is_empty() {
            eprintln!("usage: cargo xtask setup");
            return Some(2);
        }
        return Some(setup::setup(settings));
    }
    if name == "emulator-crashes" {
        let [folder, pid] = rest else {
            eprintln!("usage: cargo xtask emulator-crashes <lane's folder> <pid>");
            return Some(2);
        };
        let Ok(pid) = pid.parse::<u32>() else {
            eprintln!("shared-ci {name}: {pid} is no process id");
            return Some(2);
        };
        let root = match git::root_for(name) {
            Ok(root) => root,
            Err(code) => return Some(code),
        };
        for line in devices::emulator_crashes(&root.join(folder), pid) {
            println!("{line}");
        }
        return Some(0);
    }
    if name == "full" {
        let (mac, at) = match rest {
            [mac @ ("m1" | "m5")] => (*mac, None),
            [mac @ ("m1" | "m5"), "--at", hash] => (*mac, Some(*hash)),
            _ => {
                eprintln!("usage: cargo xtask full m1|m5 [--at <hash>]");
                return Some(2);
            }
        };
        if let Some(hash) = at {
            return Some(match bars::started(settings, mac, hash) {
                Ok(()) => 0,
                Err(said) => {
                    eprintln!("shared-ci {name}: {said}");
                    1
                }
            });
        }
        let root = match git::root_for(name) {
            Ok(root) => root,
            Err(code) => return Some(code),
        };
        raise_open_files();
        return Some(match bars::full(&root, settings, mac) {
            Ok(code) => code,
            Err(said) if said == devices::STOPPED || steps::stopped() => 130,
            Err(said) => {
                eprintln!("shared-ci {name}: {said}");
                1
            }
        });
    }
    if name == "lane" {
        let Some((lane, given)) = rest.split_first() else {
            eprintln!("usage: cargo xtask lane <lane> [nextest's arguments]");
            return Some(2);
        };
        let root = match git::root_for(name) {
            Ok(root) => root,
            Err(code) => return Some(code),
        };
        let given: Vec<String> = given.iter().map(|arg| (*arg).to_owned()).collect();
        raise_open_files();
        let ran = if let ["--on", host, "--at", at, ..] = rest.get(1..).unwrap_or_default() {
            remote::run(
                &root,
                settings,
                lane,
                host,
                at,
                given.get(4..).unwrap_or_default(),
            )
        } else if given.iter().any(|arg| arg == "--on" || arg == "--at") {
            eprintln!(
                "usage: cargo xtask lane <lane> --on <host> --at <rev> [nextest's arguments]"
            );
            return Some(2);
        } else if settings
            .lanes
            .is_some_and(|lanes| bars::is_bar(&lanes, lane))
        {
            bars::run(&root, settings, lane, &given)
        } else {
            lane::run(&root, settings, lane, &given)
        };
        return Some(match ran {
            Ok(code) => code,
            Err(said) if said == devices::STOPPED || steps::stopped() => 130,
            Err(said) => {
                eprintln!("shared-ci {name}: {said}");
                1
            }
        });
    }
    if name == "lane-stop" {
        let [lane, id] = rest else {
            eprintln!("usage: cargo xtask lane-stop <lane> <id>");
            return Some(2);
        };
        return Some(with_device(settings, name, lane, |_, _, device| {
            devices::stop(&device, id);
            Ok(())
        }));
    }
    if !matches!(
        name,
        "lane-ports" | "lane-device" | "lane-beside" | "lane-driver" | "lane-boot" | "lane-summary"
    ) {
        return None;
    }
    if name == "lane-boot" {
        let (lane, built) = match rest {
            [lane] => (*lane, None),
            [lane, built] => (*lane, Some(Path::new(*built))),
            _ => {
                eprintln!("usage: cargo xtask lane-boot <lane> [<built>]");
                return Some(2);
            }
        };
        return Some(with_device(settings, name, lane, |lanes, named, device| {
            let root = git::root_for(name).map_err(|_| String::new())?;
            let site = table::ports(lanes, named).site;
            let used = devices::use_of(lanes, lane)?;
            let dir = root.join(crate::site::TARGET).join(lane);
            // An app lane's built app started over once its device is up.
            let start = match built {
                None => None,
                Some(_) if !matches!(used, devices::Use::App { .. }) => {
                    return Err(format!("{lane} is no app lane (the settings' apps)"));
                }
                Some(built) if !built.exists() => {
                    return Err(format!("no app at {}", built.display()));
                }
                Some(built) => Some((app::start(&root, settings, lanes, lane, &dir)?, built)),
            };
            let holder = claim::holder(&root, lane);
            let booted = devices::boot(lanes, &device, &dir, site, used, &holder)?;
            if let Some((start, built)) = &start {
                app::clear_why(&dir);
                app::start_over(start, &device, &booted, built)?;
            }
            println!("{}\t{}", booted.id, booted.driver);
            while !steps::stopped() {
                std::thread::sleep(steps::TICK);
            }
            Err(devices::STOPPED.to_owned())
        }));
    }
    // `lane-summary` alone may name the lane's folder under target/e2e
    // (`app-ios-27-release`), a plain name.
    let (lane, folder) = match rest {
        [lane] => (*lane, *lane),
        [lane, folder]
            if name == "lane-summary"
                && !folder.is_empty()
                && !folder.contains('/')
                && !folder.starts_with('.') =>
        {
            (*lane, *folder)
        }
        _ if name == "lane-summary" => {
            eprintln!("usage: cargo xtask lane-summary <lane> [<folder under target/e2e>]");
            return Some(2);
        }
        _ => {
            eprintln!("usage: cargo xtask {name} <lane>");
            return Some(2);
        }
    };
    let Some(lanes) = settings.lanes else {
        eprintln!("shared-ci {name}: no lanes in this project's settings (lanes)");
        return Some(1);
    };
    let named = match table::named(&lanes, lane) {
        Ok(named) => named,
        Err(said) => {
            eprintln!("shared-ci {name}: {said}");
            return Some(2);
        }
    };
    Some(match name {
        "lane-summary" => {
            let root = match git::root_for(name) {
                Ok(root) => root,
                Err(code) => return Some(code),
            };
            print!(
                "{}",
                bars::lane_summary(&root.join(crate::site::TARGET).join(folder), folder)
            );
            0
        }
        "lane-ports" => {
            let ports = table::ports(&lanes, &named);
            println!(
                "{} {} {} {} {}",
                ports.site, ports.smtp, ports.web, ports.driver, ports.wda
            );
            0
        }
        "lane-device" => {
            match table::device(&lanes, lane) {
                Some(table::Given::Simulator(name)) => println!("simulator {name}"),
                Some(table::Given::Emulator { avd, port }) => println!("emulator {avd} {port}"),
                None => println!("none"),
            }
            0
        }
        "lane-driver" => {
            let port = table::ports(&lanes, &named).driver;
            match drivers::driven(&lanes, &named, port) {
                Ok(driven) => {
                    println!("{}\n{}", driven.driver.join("\t"), driven.binary);
                    0
                }
                Err(said) => {
                    eprintln!("shared-ci {name}: {said}");
                    1
                }
            }
        }
        _ => {
            let root = match git::root_for(name) {
                Ok(root) => root,
                Err(code) => return Some(code),
            };
            let others: Vec<String> = running::running(&root, &running::held_here())
                .into_iter()
                .filter(|other| other != lane)
                .collect();
            match table::beside(&lanes, lane, &others) {
                Ok(()) => 0,
                Err(said) => {
                    eprintln!("shared-ci {name}: {said}");
                    1
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

    /// A lane started from a shell at 256 open files runs with more.
    #[test]
    fn the_open_files_limit_is_raised_from_a_shells_256() {
        let limit = getrlimit(Resource::Nofile);
        setrlimit(
            Resource::Nofile,
            Rlimit {
                current: Some(256),
                maximum: limit.maximum,
            },
        )
        .expect("the limit lowered");
        raise_open_files();
        let raised = getrlimit(Resource::Nofile).current.unwrap_or(u64::MAX);
        assert!(raised >= 10_240, "{raised}");
    }
}
