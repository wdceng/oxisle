//! A lane's device: an iOS Simulator found by its runtime and name and
//! booted within three minutes, or an Android emulator booted cold, the
//! lane's site port reversed to the Mac and its Chrome (an app lane's
//! webview) given its own chromedriver. Stopped when what booted it is
//! dropped, a failed boot too.

use std::{
    fs::{self, File},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub use crate::steps::STOPPED;
use crate::{Lanes, log, nextest, steps};

use super::{
    claim::Claim,
    drivers,
    table::{self, Given, given, set},
};

/// How long a device has to boot.
pub(crate) const BOOT_WITHIN: Duration = Duration::from_secs(180);
/// How long an emulator has to stop when asked, before its process is.
const STOP_WITHIN: Duration = Duration::from_secs(20);
/// How long one adb call may take, and one that installs an app.
const ADB_WITHIN: Duration = Duration::from_secs(120);
const INSTALL_WITHIN: Duration = Duration::from_secs(600);
/// How long a closing emulator's port is waited for before it is another's.
const PORT_FREE_WITHIN: Duration = Duration::from_secs(10);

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
    /// The device's claim, let go once it is shut down; none where the
    /// caller holds it (the pictures).
    claim: Option<Claim>,
}

impl Booted {
    /// The emulator's process id; none for a Simulator.
    pub fn emulator_pid(&self) -> Option<u32> {
        self.emulator.as_ref().map(Child::id)
    }

    /// Its claim, taken out to boot the device again under it.
    pub(super) fn claim_kept(&mut self) -> Option<Claim> {
        self.claim.take()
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

/// A device a run uses: one it booted, shut down when dropped, or one it
/// found running, left as it is.
#[derive(Debug)]
pub(crate) enum Taken {
    Borrowed(String),
    Booted(Booted),
}

impl Taken {
    /// The Simulator's UDID or the emulator's adb serial.
    pub(crate) fn id(&self) -> &str {
        match self {
            Self::Borrowed(id) => id,
            Self::Booted(booted) => &booted.id,
        }
    }

    /// Whether the run booted it.
    pub(crate) fn owned(&self) -> bool {
        matches!(self, Self::Booted(_))
    }
}

/// What a lane's device is for: a browser's lane (`low` a low bar's), an
/// app's on the system its name ends with (`appium`: driven by Appium, so
/// an emulator needs no chromedriver), or the app's pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    Browser { low: bool },
    App { system: u32, appium: bool },
    Pictures,
}

/// What the lane `lane` uses its device for; an app lane whose name names
/// no system, with no device, or on iOS outside `appium`, refused.
pub fn use_of(lanes: &Lanes, lane: &str) -> Result<Use, String> {
    let Some(app) = table::app(lanes, lane) else {
        return Ok(Use::Browser {
            low: lane.ends_with("-low"),
        });
    };
    let (_, system) = table::kind_and_system(app.lane)
        .ok_or_else(|| format!("the app lane {lane} names no system (app-ios-27)"))?;
    let appium = lanes.appium.contains(&lane);
    match table::device(lanes, lane) {
        None => Err(format!("the app lane {lane} has no device (devices)")),
        Some(Given::Simulator(_)) if !appium => {
            Err(format!("the iOS app lane {lane} is not in appium"))
        }
        Some(_) => Ok(Use::App { system, appium }),
    }
}

/// The iOS a Simulator boots for `used`: the low bar's, else the newest.
pub(super) fn runtime_of(lanes: &Lanes, used: Use) -> String {
    if used == (Use::Browser { low: true }) {
        given("E2E_IOS_LOW", lanes.ios.1)
    } else {
        given("E2E_IOS", lanes.ios.0)
    }
}

/// The major number of a version (`27.3`: 27).
fn major(version: &str) -> Option<u32> {
    drivers::first_number(version.trim()).parse().ok()
}

/// The lane's device booted under its `claim`, held until it is shut down,
/// its output's files in `dir`; `site` the lane's site port, reversed on an
/// emulator; `used` what the lane uses it for.
pub fn boot(
    lanes: &Lanes,
    device: &Given,
    dir: &Path,
    site: u16,
    used: Use,
    claim: Claim,
) -> Result<Booted, String> {
    fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let mut booted = boot_claimed(lanes, device, dir, site, used)?;
    booted.claim = Some(claim);
    Ok(booted)
}

/// `boot` once the device is claimed.
fn boot_claimed(
    lanes: &Lanes,
    device: &Given,
    dir: &Path,
    site: u16,
    used: Use,
) -> Result<Booted, String> {
    match device {
        Given::Simulator(name) => {
            let runtime = runtime_of(lanes, used);
            // An app lane boots the iOS its name says, none other.
            if let Use::App { system, .. } = used
                && major(&runtime) != Some(system)
            {
                return Err(format!(
                    "the app lane is for iOS {system}, the Simulator's runtime is {runtime} (E2E_IOS)"
                ));
            }
            boot_simulator(dir, name, &runtime)
        }
        Given::Emulator { avd, port } => {
            let low_chrome = (used == Use::Browser { low: true }).then(|| {
                given(
                    "E2E_ANDROID_LOW_CHROME",
                    &lanes.android_low_chrome.to_string(),
                )
            });
            boot_emulator(dir, avd, *port, Some(site), used, low_chrome.as_deref())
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
pub(crate) struct Ran {
    pub(crate) ok: bool,
    pub(crate) out: String,
    pub(crate) err: String,
}

impl Ran {
    /// Its two streams together, as `2>&1` reads them.
    pub(crate) fn said(&self) -> String {
        format!("{}{}", self.out, self.err)
    }
}

/// `program` run as a step within `limit`, what it wrote kept in files in
/// `dir` meanwhile.
pub(crate) fn run(
    dir: &Path,
    program: &str,
    args: &[&str],
    limit: Option<Duration>,
) -> Result<Ran, String> {
    let (outcome, out, err) = steps::captured(steps::command(program).args(args), limit, dir)?;
    let mut ran = Ran {
        ok: matches!(&outcome, steps::Outcome::Exited(status) if status.success()),
        out,
        err,
    };
    match (outcome, limit) {
        (steps::Outcome::Stopped, _) => return Err(STOPPED.to_owned()),
        (steps::Outcome::OutOfTime, Some(limit)) => {
            ran.err = format!("{}\nno answer within {} s", ran.err, limit.as_secs());
        }
        _ => {}
    }
    Ok(ran)
}

/// A pause a stop ends; none at all with E2E_DEVICE_WAITS=0 (the tests').
pub(crate) fn pause(length: Duration) -> Result<(), String> {
    let length = if set("E2E_DEVICE_WAITS").as_deref() == Some("0") {
        Duration::ZERO
    } else {
        length
    };
    let end = Instant::now() + length;
    loop {
        if steps::stopped() {
            return Err(STOPPED.to_owned());
        }
        if Instant::now() >= end {
            return Ok(());
        }
        thread::sleep(steps::TICK);
    }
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
pub(crate) fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

// ------------------------------------------------------------ the Simulator

/// An available Simulator as `simctl list devices -j` lists it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Simulator {
    /// Its iOS runtime's version, `[27, 3]`.
    pub(crate) version: Vec<u32>,
    pub(crate) udid: String,
    /// `Shutdown`, `Booting`, `Booted`, `Shutting Down`.
    pub(crate) state: String,
}

/// The available Simulators named `name`, one an iOS runtime that has it,
/// from `simctl list devices -j`'s answer.
pub(crate) fn simulators(listed: &str, name: &str) -> Vec<Simulator> {
    const RUNTIME: &str = "com.apple.CoreSimulator.SimRuntime.iOS-";
    let Ok(listed) = serde_json::from_str::<serde_json::Value>(listed) else {
        return Vec::new();
    };
    let Some(runtimes) = listed.get("devices").and_then(serde_json::Value::as_object) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (runtime, devices) in runtimes {
        let Some(version) = runtime.strip_prefix(RUNTIME) else {
            continue;
        };
        let version: Vec<u32> = version.split('-').filter_map(|n| n.parse().ok()).collect();
        for device in devices.as_array().into_iter().flatten() {
            let field = |key: &str| device.get(key).and_then(serde_json::Value::as_str);
            let available = device
                .get("isAvailable")
                .and_then(serde_json::Value::as_bool)
                == Some(true);
            if available
                && field("name") == Some(name)
                && let Some(udid) = field("udid")
            {
                found.push(Simulator {
                    version: version.clone(),
                    udid: udid.to_owned(),
                    state: field("state").unwrap_or_default().to_owned(),
                });
            }
        }
    }
    found
}

/// The Simulator `name` on the newest iOS runtime that has it.
pub(crate) fn newest_simulator(listed: &str, name: &str) -> Option<Simulator> {
    simulators(listed, name)
        .into_iter()
        .max_by(|a, b| a.version.cmp(&b.version))
}

/// The available device `name` on the iOS `runtime`, from `simctl list
/// devices -j`'s answer.
pub(super) fn simulator_on(listed: &str, runtime: &str, name: &str) -> Option<Simulator> {
    let wanted: Vec<u32> = runtime.split('.').filter_map(|n| n.parse().ok()).collect();
    simulators(listed, name)
        .into_iter()
        .find(|simulator| simulator.version == wanted)
}

/// The Simulator `id`'s boot waited for, up to three minutes.
pub(crate) fn simulator_bootstatus(dir: &Path, id: &str) -> Result<Ran, String> {
    run(
        dir,
        "xcrun",
        &["simctl", "bootstatus", id, "-b"],
        Some(BOOT_WITHIN),
    )
}

/// Whether a boot's words say its runtime is not there (SimError 401).
fn runtime_lost(said: &str) -> bool {
    said.contains("code=401") || said.contains("runtime profile not found")
}

/// The Simulator `name` on iOS `runtime` booted (refused where it runs
/// already, its claim's holder having booted none; one shutting down waited
/// for); the Simulator service started afresh once where the boot's words
/// say its runtime is lost.
fn boot_simulator(dir: &Path, name: &str, runtime: &str) -> Result<Booted, String> {
    let mut waits = BOOT_WITHIN.as_secs() / 2;
    loop {
        let listed = run(dir, "xcrun", &["simctl", "list", "devices", "-j"], None)?;
        let simulator = simulator_on(&listed.out, runtime, name).ok_or_else(|| {
            format!(
                "no {name} on the iOS {runtime} Simulator (docs/prerequisites.md, Browsers and devices)"
            )
        })?;
        match simulator.state.as_str() {
            // Claimed, yet running: started by hand, or by a run that took no claim.
            "Booted" | "Booting" => {
                return Err(format!(
                    "the Simulator {name} runs already, no shared CI run claims it: close it"
                ));
            }
            "Shutting Down" if waits == 0 => {
                return Err(format!(
                    "the Simulator {name} did not shut down within {} s",
                    BOOT_WITHIN.as_secs()
                ));
            }
            "Shutting Down" => {
                waits -= 1;
                pause(Duration::from_secs(2))?;
            }
            _ => return boot_simulator_id(dir, name, &simulator.udid),
        }
    }
}

/// The Simulator `id` (`name`) booted within three minutes, as
/// `boot_simulator` boots it.
pub(crate) fn boot_simulator_id(dir: &Path, name: &str, id: &str) -> Result<Booted, String> {
    let booted = Booted {
        id: id.to_owned(),
        driver: String::new(),
        emulator: None,
        claim: None,
    };
    let boot = || run(dir, "xcrun", &["simctl", "boot", id], None);
    let status = || simulator_bootstatus(dir, id);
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
pub(super) fn reports_since(
    folder: &Path,
    since: Option<std::time::SystemTime>,
    wanted: impl Fn(&str) -> bool,
) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = files_under(folder, wanted)
        .into_iter()
        .filter(|(_, at)| since.is_some_and(|since| *at > since))
        .map(|(path, _)| path)
        .collect();
    found.sort();
    found
}

/// macOS's crash reports' folder.
pub(super) fn reports() -> PathBuf {
    log::home()
        .unwrap_or_default()
        .join("Library/Logs/DiagnosticReports")
}

/// The files in `folder` and its subfolders whose names `wanted` takes,
/// each with its last change.
pub fn files_under(
    folder: &Path,
    wanted: impl Fn(&str) -> bool,
) -> Vec<(PathBuf, std::time::SystemTime)> {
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
                && let Ok(at) = meta.modified()
            {
                found.push((entry.path(), at));
            }
        }
    }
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
    let found: Vec<String> = reports_since(&reports(), since, |file| {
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
    crashes(&reports(), since, pid)
}

/// `emulator_crashes` from the reports in `reports`.
fn crashes(reports: &Path, since: Option<std::time::SystemTime>, pid: u32) -> Vec<String> {
    reports_since(reports, since, |name| {
        name.starts_with("qemu-system-") && name.ends_with(".ips")
    })
    .iter()
    .filter_map(|path| {
        let text = nextest::text_of(path)?;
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
    printed(&adb(), &["-s", id, "logcat", "-b", "crash", "-d"])
}

/// The Simulator `id` shut down.
fn stop_simulator(id: &str) {
    within(
        steps::command("xcrun").args(["simctl", "shutdown", id]),
        STOP_WITHIN,
    );
}

// ------------------------------------------------------------ the emulator

/// The Android SDK: ANDROID_SDK_ROOT's, ANDROID_HOME's, or Homebrew's.
pub fn android_sdk() -> String {
    set("ANDROID_SDK_ROOT")
        .or_else(|| set("ANDROID_HOME"))
        .unwrap_or_else(|| "/opt/homebrew/share/android-commandlinetools".to_owned())
}

/// The SDK's adb.
pub fn adb() -> String {
    format!("{}/platform-tools/adb", android_sdk())
}

/// `adb` on the device `serial`, as a step: a call that hangs (a wedged
/// console) has failed at its limit, an install's longer.
pub(crate) fn adb_on(dir: &Path, serial: &str, args: &[&str]) -> Result<Ran, String> {
    let mut words = vec!["-s", serial];
    words.extend_from_slice(args);
    let limit = if args.first().is_some_and(|word| word.starts_with("install")) {
        INSTALL_WITHIN
    } else {
        ADB_WITHIN
    };
    run(dir, &adb(), &words, Some(limit))
}

/// `adb_on` whose failure is said with adb's last line.
pub(crate) fn adb_must(dir: &Path, serial: &str, args: &[&str]) -> Result<Ran, String> {
    let said = adb_on(dir, serial, args)?;
    if said.ok {
        Ok(said)
    } else {
        Err(format!(
            "adb {}: {}",
            args.join(" "),
            last_lines(&said.said(), 1)
        ))
    }
}

/// `adb` on `serial` run within 20 s even after a stop, for what is put
/// back on every way out; its failure unsaid.
pub(crate) fn adb_after(serial: &str, args: &[&str]) {
    within(
        steps::command(adb()).args(["-s", serial]).args(args),
        STOP_WITHIN,
    );
}

/// The devices `adb devices` lists, each serial with its state.
pub(crate) fn listed_devices(devices: &str) -> Vec<(String, String)> {
    devices
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let serial = parts.next()?.trim();
            let state = parts.next()?.trim();
            (!serial.is_empty() && parts.next().is_none())
                .then(|| (serial.to_owned(), state.to_owned()))
        })
        .collect()
}

/// The serial of the emulator of `avd` among the emulators `adb devices`
/// listed (`devices`), in any state (offline while booting), each asked
/// its AVD's name within a limit: a console that does not answer (another
/// run's wedged emulator) is not this AVD.
pub(crate) fn avd_serial(dir: &Path, devices: &str, avd: &str) -> Result<Option<String>, String> {
    for (serial, _) in listed_devices(devices) {
        if !serial.starts_with("emulator-") {
            continue;
        }
        let asked = run(
            dir,
            &adb(),
            &["-s", &serial, "emu", "avd", "name"],
            Some(STOP_WITHIN),
        )?;
        if asked.ok && asked.out.lines().next().map(str::trim) == Some(avd) {
            return Ok(Some(serial));
        }
    }
    Ok(None)
}

/// Whether the emulator `serial` has finished booting, asked every 2 s for
/// up to three minutes while `alive` says its process lives.
pub(crate) fn emulator_booted(
    dir: &Path,
    serial: &str,
    mut alive: impl FnMut() -> bool,
) -> Result<bool, String> {
    let started = Instant::now();
    for _ in 0..BOOT_WITHIN.as_secs() / 2 {
        let answer = adb_on(dir, serial, &["shell", "getprop", "sys.boot_completed"])?;
        if answer.out.trim() == "1" {
            return Ok(true);
        }
        if !alive() || started.elapsed() >= BOOT_WITHIN {
            return Ok(false);
        }
        pause(Duration::from_secs(2))?;
    }
    Ok(false)
}

/// Where the AVDs are: `ANDROID_AVD_HOME`, else `ANDROID_USER_HOME/avd`,
/// else `~/.android/avd`.
fn avd_home() -> Result<PathBuf, String> {
    if let Some(home) = set("ANDROID_AVD_HOME") {
        return Ok(PathBuf::from(home));
    }
    if let Some(home) = set("ANDROID_USER_HOME") {
        return Ok(PathBuf::from(home).join("avd"));
    }
    log::home()
        .map(|home| home.join(".android/avd"))
        .map_err(|error| format!("{error:#}"))
}

/// Whether this Mac has the emulator `avd`.
pub(crate) fn avd_exists(avd: &str) -> Result<bool, String> {
    Ok(avd_home()?.join(format!("{avd}.avd")).is_dir())
}

/// The package manager of the emulator `serial` waited for, up to 60 s: a
/// fresh boot says it is done a moment before it takes an install.
pub(crate) fn package_manager_up(dir: &Path, serial: &str) -> Result<(), String> {
    for _ in 0..30 {
        let said = adb_on(dir, serial, &["shell", "pm", "path", "android"])?;
        if said.out.lines().any(|line| line.starts_with("package:")) {
            break;
        }
        pause(Duration::from_secs(2))?;
    }
    Ok(())
}

/// The Android NDK: NDK_HOME's, or the SDK's newest by name.
pub fn android_ndk() -> Result<String, String> {
    if let Some(ndk) = set("NDK_HOME") {
        return Ok(ndk);
    }
    let parent = Path::new(&android_sdk()).join("ndk");
    let mut folders: Vec<PathBuf> = fs::read_dir(&parent)
        .map_err(|error| format!("{}: {error}", parent.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
        .pop()
        .map(|folder| folder.display().to_string())
        .ok_or_else(|| format!("no NDK under {}", parent.display()))
}

/// Whether `adb devices` lists an emulator, another lane's on the one adb
/// server.
fn an_emulator_listed(devices: &str) -> bool {
    listed_devices(devices).iter().any(|(serial, state)| {
        serial
            .strip_prefix("emulator-")
            .is_some_and(|port| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
            && matches!(state.as_str(), "device" | "offline" | "unauthorized")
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

/// The emulator `avd` on console `port` booted cold (refused where one of
/// `avd` runs already, its claim's holder having booted none, or another's
/// is on `port`), `site` (where given)
/// reversed to the Mac's; its engine (an app's webview, else Chrome)
/// updated and then held, the low bar's Chrome refused unless it is
/// `low_chrome`; an app's Android refused unless its lane's; then its
/// chromedriver, none for the pictures.
pub(crate) fn boot_emulator(
    dir: &Path,
    avd: &str,
    port: u16,
    site: Option<u16>,
    used: Use,
    low_chrome: Option<&str>,
) -> Result<Booted, String> {
    if !avd_exists(avd)? {
        return Err(format!(
            "no Android emulator {avd} (docs/prerequisites.md, Browsers and devices)"
        ));
    }
    let sdk = android_sdk();
    let adb = adb();
    let device = format!("emulator-{port}");
    let on_device = |args: &[&str]| adb_on(dir, &device, args);
    let devices = run(dir, &adb, &["devices"], None)?.out;
    // Claimed, yet running: started by hand or by an older pin, a second of it would die.
    if let Some(serial) = avd_serial(dir, &devices, avd)? {
        return Err(format!(
            "the AVD {avd} runs already as {serial}, claimed by no shared CI run on this Mac (one started by hand, or a pin before v1.20.2): close it"
        ));
    }
    // Another AVD's on this port would answer to the lane's serial, its boot
    // and its stop: one just closed leaves the list within seconds.
    let mut devices = devices;
    let mut waited = Duration::ZERO;
    while listed_devices(&devices)
        .iter()
        .any(|(serial, _)| *serial == device)
    {
        if waited >= PORT_FREE_WITHIN {
            return Err(format!(
                "{device} is another emulator's, not the AVD {avd}'s: close it, or give the lane another port (devices)"
            ));
        }
        pause(Duration::from_secs(1))?;
        waited += Duration::from_secs(1);
        devices = run(dir, &adb, &["devices"], None)?.out;
    }
    // The adb server started again where no other lane's emulator is on
    // it: a server a shell at 256 open files started keeps 256 for good.
    if an_emulator_listed(&devices) {
        eprintln!("the adb server kept as found, another lane's emulator on it");
    } else {
        run(dir, &adb, &["kill-server"], None)?;
        run(dir, &adb, &["start-server"], None)?;
    }
    // The Mac's GPU with Vulkan off (MoltenVK crashed it mid-lane), a cold
    // boot (a resumed one kept the day before's clock); an app's on
    // swiftshader: with no window, the GPU gave its webview no OpenGL ES.
    let (gpu, engine, package) = match used {
        Use::Browser { .. } => ("host", "Chrome", "com.android.chrome"),
        Use::App { .. } | Use::Pictures => (
            "swiftshader_indirect",
            "webview",
            "com.google.android.webview",
        ),
    };
    let gpu = given("E2E_EMULATOR_GPU", gpu);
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
        claim: None,
    };
    let up = emulator_booted(dir, &device, || {
        booted
            .emulator
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    })?;
    if !up {
        return Err(format!(
            "the {avd} emulator did not boot; {}:\n{}",
            log_path.display(),
            last_lines(&nextest::read(&log_path), 20)
        ));
    }
    // An app lane runs on the Android its name says, none other.
    if let Use::App { system, .. } = used {
        let release = on_device(&["shell", "getprop", "ro.build.version.release"])?.out;
        if major(&release) != Some(system) {
            return Err(format!(
                "the app lane is for Android {system}, the {avd} emulator runs {}",
                release.trim()
            ));
        }
    }
    // The emulator's localhost is its own: the lane's port reversed to the
    // Mac's, so its Chrome reaches the site at the same address.
    if let Some(site) = site {
        let tcp = format!("tcp:{site}");
        let reversed = on_device(&["reverse", &tcp, &tcp])?;
        if !reversed.ok {
            return Err(format!(
                "the {avd} emulator did not boot: adb reverse {tcp}: {}",
                last_lines(&reversed.said(), 3)
            ));
        }
    }
    let version = || {
        on_device(&["shell", "dumpsys", "package", package]).map(|dumped| version_name(&dumped.out))
    };
    let mut chrome = version()?;
    if let Some(low_chrome) = low_chrome {
        chrome = low_chrome_ready(avd, &chrome, low_chrome, version, |args| {
            adb_must(dir, &device, args).map(|_| ())
        })?;
    } else {
        // The engine as new as the Play Store makes it, then held: an
        // update mid-lane left the lane's driver behind. Watched until its
        // version holds 30 s (90 s at most), the Play Store then off.
        on_device(&["shell", "pm", "enable", "com.android.vending"])?;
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
                eprintln!("{avd}'s {engine} moved from {chrome} to {now} as it booted");
                chrome = now;
                held = 0;
            }
        }
        on_device(&[
            "shell",
            "pm",
            "disable-user",
            "--user",
            "0",
            "com.android.vending",
        ])?;
    }
    // Appium's UiAutomator2 drives a native app: no chromedriver to fetch.
    if !matches!(used, Use::Pictures | Use::App { appium: true, .. }) {
        booted.driver = chromedriver(&chrome, engine)?;
    }
    Ok(booted)
}

/// The low bar's Chrome made the image's own: the Play Store turned off
/// first, so no update comes back; where Chrome is newer than the floor,
/// its updates uninstalled and its version read again; refused unless it
/// is then the floor. Its major on success.
fn low_chrome_ready(
    avd: &str,
    chrome: &str,
    low_chrome: &str,
    version: impl Fn() -> Result<String, String>,
    on_device: impl Fn(&[&str]) -> Result<(), String>,
) -> Result<String, String> {
    on_device(&[
        "shell",
        "pm",
        "disable-user",
        "--user",
        "0",
        "com.android.vending",
    ])?;
    let newer = matches!(
        (chrome.parse::<u32>(), low_chrome.parse::<u32>()),
        (Ok(chrome), Ok(floor)) if chrome > floor
    );
    let chrome = if newer {
        eprintln!(
            "{avd}'s Chrome is {chrome}, above the floor's {low_chrome}: its updates uninstalled"
        );
        on_device(&[
            "shell",
            "pm",
            "uninstall-system-updates",
            "com.android.chrome",
        ])?;
        version()?
    } else {
        chrome.to_owned()
    };
    if chrome != low_chrome {
        return Err(format!(
            "the low bar's Chrome is {chrome} on {avd}, not {low_chrome} (docs/prerequisites.md, the low bar)"
        ));
    }
    Ok(chrome)
}

/// The chromedriver of Android's Chrome or webview (`engine`) at major
/// `chrome` (CHROMEDRIVER_ANDROID names another), fetched where missing.
fn chromedriver(chrome: &str, engine: &str) -> Result<String, String> {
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
            "chromedriver {chrome} for the emulator's {engine} is missing: {} (docs/prerequisites.md, Browsers and devices)",
            path.display()
        ))
    }
}

/// The emulator `id` asked to stop within 20 s: an `emu kill` that hung
/// held the Mac's one adb server for an hour.
fn stop_emulator(id: &str) {
    within(
        steps::command(adb()).args(["-s", id, "emu", "kill"]),
        STOP_WITHIN,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device's command that hangs has failed at its limit, said.
    #[test]
    fn a_call_past_its_limit_has_failed() {
        let dir = std::env::temp_dir().join(format!("shared-ci-limit-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("a folder");
        let ran = run(&dir, "sleep", &["60"], Some(Duration::from_secs(1))).expect("it ran");
        let _ = fs::remove_dir_all(&dir);
        assert!(!ran.ok);
        assert_eq!(last_lines(&ran.said(), 1), "no answer within 1 s");
    }

    /// The UDID `simulator_on` finds.
    fn udid(listed: &str, runtime: &str, name: &str) -> Option<String> {
        simulator_on(listed, runtime, name).map(|found| found.udid)
    }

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
    fn a_simulator_is_found_on_the_newest_runtime_that_has_it() {
        let listed = r#"{"devices": {
            "com.apple.CoreSimulator.SimRuntime.iOS-26-2": [
                {"name": "iPhone 17e", "udid": "OLD", "state": "Booted", "isAvailable": true}],
            "com.apple.CoreSimulator.SimRuntime.iOS-27-3": [
                {"name": "iPhone 17e", "udid": "NEW", "state": "Shutdown", "isAvailable": true},
                {"name": "iPhone Duo", "udid": "DUO", "state": "Shutdown", "isAvailable": true}],
            "com.apple.CoreSimulator.SimRuntime.iOS-28-0": [
                {"name": "iPhone 17e", "udid": "GONE", "state": "Shutdown", "isAvailable": false}],
            "com.apple.CoreSimulator.SimRuntime.watchOS-12-0": [
                {"name": "iPhone 17e", "udid": "WATCH", "state": "Shutdown", "isAvailable": true}]}}"#;
        assert_eq!(
            newest_simulator(listed, "iPhone 17e"),
            Some(Simulator {
                version: vec![27, 3],
                udid: "NEW".to_owned(),
                state: "Shutdown".to_owned()
            })
        );
        assert_eq!(simulators(listed, "iPhone 17e").len(), 2);
        assert_eq!(udid(listed, "26.2", "iPhone 17e").as_deref(), Some("OLD"));
        assert_eq!(newest_simulator(listed, "iPad mini (A17 Pro)"), None);
        assert_eq!(newest_simulator("not json", "iPhone 17e"), None);
    }

    #[test]
    fn adb_devices_lists_each_serial_with_its_state() {
        assert_eq!(
            listed_devices("List of devices attached\nemulator-5554\tdevice\nR5CT\toffline\n\n"),
            [
                ("emulator-5554".to_owned(), "device".to_owned()),
                ("R5CT".to_owned(), "offline".to_owned())
            ]
        );
        assert!(listed_devices("List of devices attached\n").is_empty());
        assert!(listed_devices("a\tb\tc\n").is_empty());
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

    /// The low bar's Chrome with these versions read after any uninstall:
    /// what it ended as, and the adb calls made.
    fn low_ready(chrome: &str, after: &str) -> (Result<String, String>, Vec<String>) {
        let calls = std::cell::RefCell::new(Vec::new());
        let ready = low_chrome_ready(
            "android-low",
            chrome,
            "124",
            || Ok(after.to_owned()),
            |args| {
                calls.borrow_mut().push(args.join(" "));
                Ok(())
            },
        );
        (ready, calls.into_inner())
    }

    #[test]
    fn the_low_bars_chrome_is_brought_down_to_its_floor() {
        let off = "shell pm disable-user --user 0 com.android.vending";
        let down = "shell pm uninstall-system-updates com.android.chrome";
        assert_eq!(
            low_ready("124", "-"),
            (Ok("124".to_owned()), vec![off.to_owned()])
        );
        assert_eq!(
            low_ready("147", "124"),
            (Ok("124".to_owned()), vec![off.to_owned(), down.to_owned()])
        );
        let (stuck, calls) = low_ready("147", "131");
        assert_eq!(
            stuck,
            Err("the low bar's Chrome is 131 on android-low, not 124 (docs/prerequisites.md, the low bar)".to_owned())
        );
        assert_eq!(calls, [off, down]);
        let (below, calls) = low_ready("120", "-");
        assert!(below.is_err_and(|said| said.contains("is 120 on android-low")));
        assert_eq!(calls, [off]);

        // A refused adb call stops the lane before the version is read.
        let refused = low_chrome_ready(
            "android-low",
            "147",
            "124",
            || Ok("124".to_owned()),
            |args| Err(format!("adb {}: refused", args.join(" "))),
        );
        assert_eq!(refused, Err(format!("adb {off}: refused")));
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

    #[test]
    fn an_app_lanes_use_is_its_system_and_a_wrong_one_refused() {
        use super::super::table::tests::{LANES as base, app};
        use crate::{AppLane, Device};
        static APPS: [AppLane; 3] = [app("app-android-17"), app("app-ios-27"), app("app-ipad")];
        static DEVICES: [(&str, Device); 2] = [
            base.devices[1],
            (
                "app-android-17",
                Device::Emulator {
                    avd: "android-phone-full",
                    variable: "SHARED_CI_TEST_NO_SUCH_AVD",
                    port: 5568,
                },
            ),
        ];
        let lanes = Lanes { apps: &[], ..base };
        assert_eq!(
            use_of(&lanes, "firefox-low"),
            Ok(Use::Browser { low: true })
        );
        assert_eq!(use_of(&lanes, "chrome"), Ok(Use::Browser { low: false }));
        let lanes = Lanes {
            apps: &APPS,
            ..base
        };
        assert_eq!(
            use_of(&lanes, "app-ipad"),
            Err("the app lane app-ipad names no system (app-ios-27)".to_owned())
        );
        assert_eq!(
            use_of(&lanes, "app-android-17"),
            Err("the app lane app-android-17 has no device (devices)".to_owned())
        );
        assert_eq!(
            use_of(&lanes, "app-ios-27"),
            Err("the iOS app lane app-ios-27 is not in appium".to_owned())
        );
        let lanes = Lanes {
            apps: &APPS,
            devices: &DEVICES,
            appium: &["app-ios-27"],
            ..base
        };
        assert_eq!(
            use_of(&lanes, "app-android-17"),
            Ok(Use::App {
                system: 17,
                appium: false
            })
        );
        assert_eq!(
            use_of(&lanes, "app-ios-27"),
            Ok(Use::App {
                system: 27,
                appium: true
            })
        );
    }

    #[test]
    fn a_versions_major_is_its_first_number() {
        assert_eq!(major("27.3"), Some(27));
        assert_eq!(major("17\n"), Some(17));
        assert_eq!(major("beta"), None);
    }
}
