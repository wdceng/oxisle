//! A lane's device: an iOS Simulator found by its runtime and name and
//! booted within three minutes, or an Android emulator booted cold, the
//! lane's site port reversed to the Mac and its Chrome given its own
//! chromedriver. Stopped when what booted it is dropped, a failed boot too.

use std::{
    fs::{self, File},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{Lanes, log, steps};

use super::{
    drivers,
    table::{Given, given},
};

/// How long a device has to boot.
const BOOT_WITHIN: Duration = Duration::from_secs(180);
/// How long an emulator has to stop when asked, before its process is.
const STOP_WITHIN: Duration = Duration::from_secs(20);
/// What a boot says when a TERM, an INT or a HUP ended it.
pub const STOPPED: &str = "stopped";

/// A booted device, shut down when dropped.
#[derive(Debug)]
pub struct Booted {
    /// The Simulator's UDID or the emulator's adb serial.
    pub id: String,
    /// The emulator's chromedriver, of its Chrome's version; empty for a
    /// Simulator, whose driver is the Mac's safaridriver.
    pub driver: String,
    /// The emulator's process.
    emulator: Option<Child>,
}

impl Booted {
    /// The emulator's process id; none for a Simulator.
    pub fn emulator_pid(&self) -> Option<u32> {
        self.emulator.as_ref().map(Child::id)
    }
}

impl Drop for Booted {
    fn drop(&mut self) {
        if self.id.is_empty() {
            return;
        }
        if self.emulator.is_some() {
            stop_emulator(&self.id);
        } else {
            stop_simulator(&self.id);
        }
        if let Some(child) = &mut self.emulator {
            let _ = steps::stop(child);
        }
    }
}

/// The lane's device booted, its output's files in `dir`; `site` the lane's
/// site port, reversed on an emulator; `low` a low bar's lane.
pub fn boot(
    lanes: &Lanes,
    device: &Given,
    dir: &Path,
    site: u16,
    low: bool,
) -> Result<Booted, String> {
    fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    match device {
        Given::Simulator(name) => {
            let runtime = if low {
                given("E2E_IOS_LOW", lanes.ios.1)
            } else {
                given("E2E_IOS", lanes.ios.0)
            };
            boot_simulator(dir, name, &runtime)
        }
        Given::Emulator { avd, port } => {
            let low_chrome = low.then(|| {
                given(
                    "E2E_ANDROID_LOW_CHROME",
                    &lanes.android_low_chrome.to_string(),
                )
            });
            boot_emulator(dir, avd, *port, site, low_chrome.as_deref())
        }
    }
}

/// A device a lane left running, shut down by its id.
pub fn stop(device: &Given, id: &str) {
    match device {
        Given::Simulator(_) => stop_simulator(id),
        Given::Emulator { .. } => stop_emulator(id),
    }
}

/// What a command said, and whether it succeeded.
struct Ran {
    ok: bool,
    out: String,
    err: String,
}

impl Ran {
    /// Its two streams together, as `2>&1` reads them.
    fn said(&self) -> String {
        format!("{}{}", self.out, self.err)
    }
}

/// `program` run as a step within `limit`, its output in files in `dir`,
/// never a pipe a stop could leave it blocked on.
fn run(dir: &Path, program: &str, args: &[&str], limit: Option<Duration>) -> Result<Ran, String> {
    let out_path = dir.join("device-out.txt");
    let err_path = dir.join("device-err.txt");
    let file =
        |path: &Path| File::create(path).map_err(|error| format!("{}: {error}", path.display()));
    let mut command = steps::command(program);
    command
        .args(args)
        .stdout(file(&out_path)?)
        .stderr(file(&err_path)?);
    let outcome = steps::run(&mut command, limit).map_err(|error| format!("{error:#}"))?;
    let read = |path: &Path| {
        let text = fs::read_to_string(path).unwrap_or_default();
        let _ = fs::remove_file(path);
        text
    };
    let ran = Ran {
        ok: matches!(&outcome, steps::Outcome::Exited(status) if status.success()),
        out: read(&out_path),
        err: read(&err_path),
    };
    if matches!(outcome, steps::Outcome::Stopped) {
        return Err(STOPPED.to_owned());
    }
    Ok(ran)
}

/// A pause a stop ends.
fn pause(length: Duration) -> Result<(), String> {
    let end = Instant::now() + length;
    while Instant::now() < end {
        if steps::stopped() {
            return Err(STOPPED.to_owned());
        }
        thread::sleep(steps::TICK);
    }
    Ok(())
}

/// A command run to its end or its limit, then stopped; for a device's
/// stop, which runs after a TERM, when every step refuses to start.
fn within(command: &mut Command, limit: Duration) {
    let Ok(mut child) = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
    else {
        return;
    };
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        thread::sleep(steps::TICK);
    }
    let _ = steps::stop(&mut child);
}

/// The last `count` lines of `text`.
fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

// ------------------------------------------------------------ the Simulator

/// The UDID of the available device `name` on the iOS `runtime`, from
/// `simctl list devices -j`'s answer.
fn udid(listed: &str, runtime: &str, name: &str) -> Option<String> {
    let key = format!(
        "com.apple.CoreSimulator.SimRuntime.iOS-{}",
        runtime.replace('.', "-")
    );
    let listed: serde_json::Value = serde_json::from_str(listed).ok()?;
    listed
        .get("devices")?
        .get(key)?
        .as_array()?
        .iter()
        .find(|device| {
            device.get("name").and_then(serde_json::Value::as_str) == Some(name)
                && device
                    .get("isAvailable")
                    .and_then(serde_json::Value::as_bool)
                    == Some(true)
        })?
        .get("udid")?
        .as_str()
        .map(str::to_owned)
}

/// Whether a boot's words say its runtime is not there (SimError 401).
fn runtime_lost(said: &str) -> bool {
    said.contains("code=401") || said.contains("runtime profile not found")
}

/// The Simulator `name` on iOS `runtime` booted; the Simulator service
/// started afresh once where the boot's words say its runtime is lost.
fn boot_simulator(dir: &Path, name: &str, runtime: &str) -> Result<Booted, String> {
    let listed = run(dir, "xcrun", &["simctl", "list", "devices", "-j"], None)?;
    let id = udid(&listed.out, runtime, name).ok_or_else(|| {
        format!(
            "no {name} on the iOS {runtime} Simulator (docs/prerequisites.md, Browsers and devices)"
        )
    })?;
    let booted = Booted {
        id: id.clone(),
        driver: String::new(),
        emulator: None,
    };
    let boot = || run(dir, "xcrun", &["simctl", "boot", &id], None);
    let status = || {
        run(
            dir,
            "xcrun",
            &["simctl", "bootstatus", &id, "-b"],
            Some(BOOT_WITHIN),
        )
    };
    let mut said = boot()?.said();
    let first = status()?;
    said.push_str(&first.said());
    if first.ok {
        return Ok(booted);
    }
    // Only a lost runtime restarts the service: after a Mac's restart it can
    // come up before the iOS image is mounted; any other failure is this
    // lane's alone, a restart would disturb the iOS lanes beside it.
    if !runtime_lost(&said) {
        return Err(format!(
            "the {name} Simulator did not boot: {}",
            last_lines(&said, 3)
        ));
    }
    eprintln!(
        "the {name} Simulator did not boot, its runtime not found; the Simulator service restarted, booting again"
    );
    run(
        dir,
        "killall",
        &["-9", "com.apple.CoreSimulator.CoreSimulatorService"],
        None,
    )?;
    pause(Duration::from_secs(3))?;
    boot()?;
    if status()?.ok {
        Ok(booted)
    } else {
        Err(format!("the {name} Simulator did not boot"))
    }
}

/// What a command printed, nothing where it could not run.
fn printed(program: &str, args: &[&str]) -> String {
    steps::command(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default()
}

/// The reports in `folder` and its subfolders newer than `since` whose
/// names `wanted` takes, sorted.
fn reports_since(
    folder: &Path,
    since: Option<std::time::SystemTime>,
    wanted: impl Fn(&str) -> bool,
) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                folders.push(entry.path());
            } else if entry.file_name().to_str().is_some_and(&wanted)
                && matches!((meta.modified().ok(), since), (Some(at), Some(since)) if at > since)
            {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    found
}

/// What a Simulator lane saw when its first session failed: the
/// Simulator's state, safaridriver's and WebDriver's words in the system
/// log, and the crash reports since the lane's seed (`dir`'s seed.log).
pub fn why(dir: &Path, name: &str, id: &str) -> String {
    let listed: Vec<String> = printed("xcrun", &["simctl", "list", "devices"])
        .lines()
        .filter(|line| line.contains(id))
        .map(str::to_owned)
        .collect();
    let listed = if listed.is_empty() {
        format!("{id} not listed")
    } else {
        listed.join("\n")
    };
    let logged = printed(
        "log",
        &[
            "show",
            "--last",
            "5m",
            "--style",
            "compact",
            "--predicate",
            r#"process == "safaridriver" OR process CONTAINS "WebDriver" OR subsystem CONTAINS "WebDriver""#,
        ],
    );
    let since = fs::metadata(dir.join("seed.log"))
        .and_then(|meta| meta.modified())
        .ok();
    let reports = log::home()
        .unwrap_or_default()
        .join("Library/Logs/DiagnosticReports");
    let found: Vec<String> = reports_since(&reports, since, |file| {
        file.contains("WebDriver")
            || file.contains("safaridriver")
            || file.contains("Simulator")
            || file.starts_with("launchd_sim")
            || file.starts_with("MobileSafari")
    })
    .iter()
    .map(|path| path.display().to_string())
    .collect();
    format!(
        "== the {name} Simulator\n{listed}\n\n== safaridriver and WebDriver in the system log, the last 5 minutes\n{}\n\n== crash reports since the lane began\n{}\n",
        last_lines(&logged, 60),
        found.join("\n")
    )
}

/// The emulator `pid`'s crashes in macOS's reports since the lane's seed
/// (`dir`'s seed.log), by its process or its parent, so the other Android
/// lane's crash beside it is not taken for this one's: each its top frame
/// and its report.
pub fn emulator_crashes(dir: &Path, pid: u32) -> Vec<String> {
    let since = fs::metadata(dir.join("seed.log"))
        .and_then(|meta| meta.modified())
        .ok();
    let reports = log::home()
        .unwrap_or_default()
        .join("Library/Logs/DiagnosticReports");
    crashes(&reports, since, pid)
}

/// `emulator_crashes` from the reports in `reports`.
fn crashes(reports: &Path, since: Option<std::time::SystemTime>, pid: u32) -> Vec<String> {
    reports_since(reports, since, |name| {
        name.starts_with("qemu-system-") && name.ends_with(".ips")
    })
    .iter()
    .filter_map(|path| {
        let text = fs::read_to_string(path).ok()?;
        let body = text.split_once('\n')?.1;
        let report: serde_json::Value = serde_json::from_str(body).ok()?;
        let named = |key: &str| report.get(key).and_then(serde_json::Value::as_u64);
        if named("pid") != Some(u64::from(pid)) && named("parentPid") != Some(u64::from(pid)) {
            return None;
        }
        let top = report
            .get("threads")
            .and_then(serde_json::Value::as_array)
            .and_then(|threads| {
                threads.iter().find(|thread| {
                    thread.get("triggered").and_then(serde_json::Value::as_bool) == Some(true)
                })
            })
            .and_then(|thread| thread.get("frames")?.get(0)?.get("symbol")?.as_str())
            .unwrap_or("?");
        Some(format!("the emulator crashed: {top} ({})", path.display()))
    })
    .collect()
}

/// The emulator `id`'s crash buffer, as adb's logcat keeps it.
pub fn crash_log(id: &str) -> String {
    let adb = format!("{}/platform-tools/adb", android_sdk());
    printed(&adb, &["-s", id, "logcat", "-b", "crash", "-d"])
}

/// The Simulator `id` shut down.
fn stop_simulator(id: &str) {
    within(
        steps::command("xcrun").args(["simctl", "shutdown", id]),
        STOP_WITHIN,
    );
}

// ------------------------------------------------------------ the emulator

/// The Android SDK, ANDROID_SDK_ROOT's or Homebrew's.
pub fn android_sdk() -> String {
    given(
        "ANDROID_SDK_ROOT",
        "/opt/homebrew/share/android-commandlinetools",
    )
}

/// Whether `adb devices` lists an emulator, another lane's on the one adb
/// server.
fn an_emulator_listed(devices: &str) -> bool {
    devices.lines().any(|line| {
        let mut parts = line.split('\t');
        let serial = parts.next().unwrap_or_default();
        let state = parts.next().unwrap_or_default();
        serial
            .strip_prefix("emulator-")
            .is_some_and(|port| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
            && matches!(state, "device" | "offline" | "unauthorized")
            && parts.next().is_none()
    })
}

/// The major version in `dumpsys package`'s first `versionName=`; empty
/// where it names none.
fn version_name(dumped: &str) -> String {
    dumped
        .split("versionName=")
        .nth(1)
        .map(|rest| rest.chars().take_while(char::is_ascii_digit).collect())
        .unwrap_or_default()
}

/// The emulator `avd` on console `port` booted cold, `site` reversed to the
/// Mac's; the top bar's Chrome updated and then held, the low bar's
/// refused unless it is `low_chrome`; then its chromedriver.
fn boot_emulator(
    dir: &Path,
    avd: &str,
    port: u16,
    site: u16,
    low_chrome: Option<&str>,
) -> Result<Booted, String> {
    let home = log::home().map_err(|error| format!("{error:#}"))?;
    if !home
        .join(".android/avd")
        .join(format!("{avd}.avd"))
        .is_dir()
    {
        return Err(format!(
            "no Android emulator {avd} (docs/prerequisites.md, Browsers and devices)"
        ));
    }
    let sdk = android_sdk();
    let adb = format!("{sdk}/platform-tools/adb");
    let device = format!("emulator-{port}");
    let adb_on = |args: &[&str]| {
        let mut words = vec!["-s", device.as_str()];
        words.extend_from_slice(args);
        run(dir, &adb, &words, None)
    };
    // The adb server started again where no other lane's emulator is on
    // it: a server a shell at 256 open files started keeps 256 for good.
    if an_emulator_listed(&run(dir, &adb, &["devices"], None)?.out) {
        eprintln!("the adb server kept as found, another lane's emulator on it");
    } else {
        run(dir, &adb, &["kill-server"], None)?;
        run(dir, &adb, &["start-server"], None)?;
    }
    // The Mac's GPU with Vulkan off (MoltenVK crashed it mid-lane), a cold
    // boot (a resumed one kept the day before's clock).
    let gpu = given("E2E_EMULATOR_GPU", "host");
    let log_path = dir.join("emulator.log");
    let log =
        File::create(&log_path).map_err(|error| format!("{}: {error}", log_path.display()))?;
    let err = log.try_clone().map_err(|error| error.to_string())?;
    let emulator = steps::command(format!("{sdk}/emulator/emulator"))
        .args(["-avd", avd, "-port", &port.to_string()])
        .args(["-no-window", "-no-audio", "-no-boot-anim", "-no-snapshot"])
        .args(["-gpu", &gpu, "-feature", "-Vulkan"])
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(err)
        .process_group(0)
        .spawn()
        .map_err(|error| format!("the {avd} emulator did not boot: {error}"))?;
    let mut booted = Booted {
        id: device.clone(),
        driver: String::new(),
        emulator: Some(emulator),
    };
    let started = Instant::now();
    loop {
        let answer = adb_on(&["shell", "getprop", "sys.boot_completed"])?;
        if answer.out.trim() == "1" {
            break;
        }
        let gone = booted
            .emulator
            .as_mut()
            .is_none_or(|child| !matches!(child.try_wait(), Ok(None)));
        if gone || started.elapsed() >= BOOT_WITHIN {
            let said = fs::read_to_string(&log_path).unwrap_or_default();
            return Err(format!(
                "the {avd} emulator did not boot; {}:\n{}",
                log_path.display(),
                last_lines(&said, 20)
            ));
        }
        pause(Duration::from_secs(2))?;
    }
    // The emulator's localhost is its own: the lane's port reversed to the
    // Mac's, so its Chrome reaches the site at the same address.
    let tcp = format!("tcp:{site}");
    let reversed = adb_on(&["reverse", &tcp, &tcp])?;
    if !reversed.ok {
        return Err(format!(
            "the {avd} emulator did not boot: adb reverse {tcp}: {}",
            last_lines(&reversed.said(), 3)
        ));
    }
    let version = || {
        adb_on(&["shell", "dumpsys", "package", "com.android.chrome"])
            .map(|dumped| version_name(&dumped.out))
    };
    let mut chrome = version()?;
    if let Some(low_chrome) = low_chrome {
        // The low bar's Chrome is the image's own, the Play Store off.
        if chrome != low_chrome {
            return Err(format!(
                "the low bar's Chrome is {chrome} on {avd}, not {low_chrome} (docs/prerequisites.md, the low bar)"
            ));
        }
    } else {
        // The top bar's Chrome as new as the Play Store makes it, then held:
        // an update mid-lane left the lane's driver behind. Watched until
        // its version holds 30 s (90 s at most), the Play Store then off.
        adb_on(&["shell", "pm", "enable", "com.android.vending"])?;
        let (mut held, mut watched) = (0, 0);
        while held < 30 && watched < 90 {
            pause(Duration::from_secs(5))?;
            watched += 5;
            let now = version()?;
            if now.is_empty() {
                held = 0;
            } else if now == chrome {
                held += 5;
            } else {
                eprintln!("{avd}'s Chrome moved from {chrome} to {now} as it booted");
                chrome = now;
                held = 0;
            }
        }
        adb_on(&[
            "shell",
            "pm",
            "disable-user",
            "--user",
            "0",
            "com.android.vending",
        ])?;
    }
    booted.driver = chromedriver(&chrome)?;
    Ok(booted)
}

/// The chromedriver of Android's Chrome `chrome` (CHROMEDRIVER_ANDROID
/// names another), fetched where missing.
fn chromedriver(chrome: &str) -> Result<String, String> {
    let named = given("CHROMEDRIVER_ANDROID", "");
    let folder = drivers::caches("chromedriver-android").join(chrome);
    let path = if named.is_empty() {
        folder.join("chromedriver-mac-arm64/chromedriver")
    } else {
        PathBuf::from(&named)
    };
    if !drivers::executable(&path) && named.is_empty() {
        drivers::fetch_chromedriver(chrome, &folder);
    }
    if drivers::executable(&path) {
        Ok(path.display().to_string())
    } else {
        Err(format!(
            "chromedriver {chrome} for the emulator's Chrome is missing: {} (docs/prerequisites.md, Browsers and devices)",
            path.display()
        ))
    }
}

/// The emulator `id` asked to stop within 20 s: an `emu kill` that hung
/// held the Mac's one adb server for an hour.
fn stop_emulator(id: &str) {
    let adb = format!("{}/platform-tools/adb", android_sdk());
    within(
        steps::command(adb).args(["-s", id, "emu", "kill"]),
        STOP_WITHIN,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_simulator_is_found_by_its_runtime_and_name_when_available() {
        let listed = r#"{"devices":{
            "com.apple.CoreSimulator.SimRuntime.iOS-27-3":[
                {"name":"iPhone 18 Pro","udid":"GONE","isAvailable":false},
                {"name":"iPhone 18 Pro","udid":"A-1","isAvailable":true}],
            "com.apple.CoreSimulator.SimRuntime.iOS-17-5":[
                {"name":"iPhone 15","udid":"B-2","isAvailable":true}]}}"#;
        assert_eq!(
            udid(listed, "27.3", "iPhone 18 Pro").as_deref(),
            Some("A-1")
        );
        assert_eq!(udid(listed, "17.5", "iPhone 15").as_deref(), Some("B-2"));
        assert_eq!(udid(listed, "17.5", "iPhone 18 Pro"), None);
        assert_eq!(udid("not json", "27.3", "iPhone 18 Pro"), None);
    }

    #[test]
    fn only_a_lost_runtime_restarts_the_simulator_service() {
        assert!(runtime_lost("SimError code=401"));
        assert!(runtime_lost("the runtime profile not found"));
        assert!(!runtime_lost("timed out"));
    }

    #[test]
    fn another_lanes_emulator_on_the_adb_server_is_seen() {
        assert!(an_emulator_listed(
            "List of devices attached\nemulator-5560\tdevice\n"
        ));
        assert!(an_emulator_listed("emulator-5562\toffline\n"));
        assert!(!an_emulator_listed(
            "List of devices attached\nR5CT\tdevice\n"
        ));
        assert!(!an_emulator_listed("emulator-5560\tbootloader\n"));
        assert!(!an_emulator_listed(""));
    }

    #[test]
    fn chromes_major_version_is_read_from_its_package() {
        assert_eq!(
            version_name("  versionName=124.0.6367.219\n  versionName=1"),
            "124"
        );
        assert_eq!(version_name("nothing"), "");
    }

    /// A macOS crash report: its header's line, then its body.
    fn report(pid: u32, parent: u32, top: &str) -> String {
        format!(
            "{{\"app_name\":\"qemu-system-aarch64\"}}\n{{\"pid\":{pid},\"parentPid\":{parent},\"threads\":[{{\"frames\":[{{\"symbol\":\"idle\"}}]}},{{\"triggered\":true,\"frames\":[{{\"symbol\":\"{top}\"}},{{\"symbol\":\"main\"}}]}}]}}\n"
        )
    }

    /// The lane's own emulator's crash is said with its top frame, by its
    /// process or its parent; another emulator's, and an older report, not.
    #[test]
    fn the_lanes_emulators_crash_is_said_with_its_top_frame() {
        let reports = std::env::temp_dir().join(format!("emulator-crash-{}", std::process::id()));
        fs::create_dir_all(&reports).expect("a folder");
        let now = std::time::SystemTime::now();
        let write = |name: &str, text: String, age: u64| {
            let path = reports.join(name);
            fs::write(&path, text).expect("a report");
            File::options()
                .write(true)
                .open(&path)
                .and_then(|file| file.set_modified(now - Duration::from_secs(age)))
                .expect("its age");
            path
        };
        let ours = write(
            "qemu-system-aarch64-1.ips",
            report(4242, 1, "vkQueueSubmit"),
            0,
        );
        let child = write(
            "qemu-system-aarch64-2.ips",
            report(4300, 4242, "gfxstream"),
            0,
        );
        write("qemu-system-aarch64-3.ips", report(999, 1, "the_other"), 0);
        write("qemu-system-aarch64-0.ips", report(4242, 1, "earlier"), 120);
        let said = crashes(&reports, Some(now - Duration::from_secs(60)), 4242);
        let _ = fs::remove_dir_all(&reports);
        assert_eq!(
            said,
            [
                format!("the emulator crashed: vkQueueSubmit ({})", ours.display()),
                format!("the emulator crashed: gfxstream ({})", child.display()),
            ]
        );
    }

    #[test]
    fn the_last_lines_are_kept_in_their_order() {
        assert_eq!(last_lines("a\nb\nc\nd\n", 3), "b\nc\nd");
        assert_eq!(last_lines("", 3), "");
    }
}
