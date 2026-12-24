//! A lane's driver and, on the low and beta bars, its browser's binary
//! (`E2E_BINARY`): the installed browser's driver, fetched anew where a
//! browser's update left it behind; the low bar's binaries at their floors.

use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

use crate::{Device, Lanes, log, steps};

use super::table::Named;

/// What a lane drives: its driver's command (none where its device brings
/// one, an emulator's Chrome) and the browser binary the tests start.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Driven {
    pub driver: Vec<String>,
    pub binary: String,
}

/// The folder `variable` names, or `own` under the Mac's caches.
pub(super) fn cache(variable: &str, own: &str) -> PathBuf {
    std::env::var_os(variable)
        .filter(|path| !path.is_empty())
        .map_or_else(|| caches(own), PathBuf::from)
}

/// `own` under the Mac's caches.
pub fn caches(own: &str) -> PathBuf {
    log::home()
        .unwrap_or_default()
        .join("Library/Caches")
        .join(own)
}

/// A file anyone may run.
pub fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// A program by its path, or a bare name on the PATH (`geckodriver`).
fn runnable(program: &str) -> bool {
    if program.contains('/') {
        executable(Path::new(program))
    } else {
        steps::on_path(program)
    }
}

/// What `program --version` says, or nothing.
fn version_said(program: &Path) -> String {
    steps::command(program)
        .arg("--version")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|said| String::from_utf8_lossy(&said.stdout).into_owned())
        .unwrap_or_default()
}

/// An app's version, its Info.plist's `CFBundleShortVersionString`.
fn app_version(app: &str) -> String {
    steps::command("defaults")
        .args([
            "read",
            &format!("{app}/Contents/Info.plist"),
            "CFBundleShortVersionString",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|said| said.status.success())
        .map(|said| String::from_utf8_lossy(&said.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// A version's first number (`27.3`: `27`).
pub(super) fn first_number(version: &str) -> &str {
    version.split('.').next().unwrap_or_default()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The first major version in what a browser says ("Google Chrome for
/// Testing 124.0.6367.207"): the number after a space and before a dot.
pub fn parse_major(said: &str) -> Option<u32> {
    said.split(' ').skip(1).find_map(|word| {
        let (number, _) = word.split_once('.')?;
        (!number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| number.parse().ok())
            .flatten()
    })
}

/// The installed Chrome's driver, `CHROMEDRIVER` where set; fetched anew
/// where Chrome's update left the cached one behind.
pub fn chromedriver() -> PathBuf {
    let given = std::env::var("CHROMEDRIVER")
        .ok()
        .filter(|path| !path.is_empty());
    let chromedriver = given.clone().map_or_else(
        || caches("chromedriver/chromedriver-mac-arm64/chromedriver"),
        PathBuf::from,
    );
    let chrome = parse_major(&version_said(Path::new(
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    )));
    if let Some(chrome) = chrome
        && given.is_none()
        && parse_major(&version_said(&chromedriver)) != Some(chrome)
    {
        fetch_chromedriver(&chrome.to_string(), &caches("chromedriver"));
    }
    chromedriver
}

/// A low lane's browser at its floor, or the refusal with both.
fn at_floor(lane: &str, floor: u32, binary: &Path) -> Result<(), String> {
    match parse_major(&version_said(binary)) {
        Some(major) if major == floor => Ok(()),
        found => Err(format!(
            "the low bar's {lane} is {}, not {floor} (docs/prerequisites.md, the low bar)",
            found.map_or_else(|| "of no version".to_owned(), |major| major.to_string())
        )),
    }
}

/// The lane's driver and binary, each refusal said before its site starts:
/// a binary missing, one off its floor, a beta's driver missing.
pub fn driven(lanes: &Lanes, named: &Named, driver_port: u16) -> Result<Driven, String> {
    let port = driver_port.to_string();
    let lane = named.lane;
    let floor = lanes
        .floors
        .iter()
        .find(|(name, _)| *name == lane)
        .map(|(_, floor)| *floor);
    // Without its floor it would drive the installed browser.
    if floor.is_none() && ["chrome-low", "firefox-low"].contains(&lane) {
        return Err(format!("{lane} has no floor in the settings (floors)"));
    }
    let device = lanes
        .devices
        .iter()
        .find(|(name, _)| *name == lane)
        .map(|(_, device)| device);
    let mut driver: Vec<String> = match (device, named.kind) {
        (Some(Device::Simulator { .. } | Device::Emulator { .. }), _)
            if lanes.appium.contains(&lane) =>
        {
            // On the loopback alone: Appium's own default is every address.
            // An emulator's under Appium (a native app's) is UiAutomator2's.
            vec![
                "appium".into(),
                "server".into(),
                "--address".into(),
                "127.0.0.1".into(),
                "--port".into(),
                port.clone(),
            ]
        }
        (Some(Device::Simulator { .. }), _) | (None, "safari") => {
            vec!["safaridriver".into(), "-p".into(), port.clone()]
        }
        (Some(Device::Emulator { .. }), _) => Vec::new(),
        (None, "chrome") => vec![text(&chromedriver()), format!("--port={port}")],
        (None, "edge") => {
            let version = app_version("/Applications/Microsoft Edge.app");
            let folder = caches("msedgedriver").join(first_number(&version));
            let msedgedriver = folder.join("msedgedriver");
            if !version.is_empty() && !executable(&msedgedriver) {
                fetch_msedgedriver(&version, &folder);
            }
            vec![text(&msedgedriver), format!("--port={port}")]
        }
        (None, "firefox") => vec!["geckodriver".into(), "--port".into(), port.clone()],
        _ => Vec::new(),
    };
    let low = cache("E2E_LOW", "e2e-floor");
    let beta = cache("E2E_BETA", "e2e-beta");
    let mut binary = String::new();
    match (lane, floor) {
        ("chrome-low", Some(floor)) => {
            binary = text(&low.join(format!("chrome-{floor}")).join(CHROME_FOR_TESTING));
            driver = vec![
                text(&low.join(format!(
                    "chromedriver-{floor}/chromedriver-mac-arm64/chromedriver"
                ))),
                format!("--port={port}"),
            ];
        }
        ("firefox-low", Some(floor)) => {
            binary = text(&low.join(format!(
                "firefox-{floor}/Firefox.app/Contents/MacOS/firefox"
            )));
        }
        ("chrome-beta", _) => {
            let newest = newest_chrome(&beta);
            let major = newest
                .as_ref()
                .map(|(major, _)| major.to_string())
                .unwrap_or_default();
            let folder = newest.map_or_else(|| beta.join("chrome-<N>"), |(_, folder)| folder);
            binary = text(&folder.join(CHROME_FOR_TESTING));
            let into = beta.join(format!("chromedriver-{major}"));
            let chromedriver = into.join("chromedriver-mac-arm64/chromedriver");
            if !major.is_empty() && !executable(&chromedriver) {
                fetch_chromedriver(&major, &into);
            }
            driver = vec![text(&chromedriver), format!("--port={port}")];
        }
        ("edge-beta", _) => {
            binary =
                "/Applications/Microsoft Edge Beta.app/Contents/MacOS/Microsoft Edge Beta".into();
            let version = app_version("/Applications/Microsoft Edge Beta.app");
            let into = beta.join(format!("msedgedriver-{}", first_number(&version)));
            let msedgedriver = into.join("msedgedriver");
            if !version.is_empty() && !executable(&msedgedriver) {
                fetch_msedgedriver(&version, &into);
            }
            driver = vec![text(&msedgedriver), format!("--port={port}")];
        }
        ("firefox-beta", _) => {
            binary = "/Applications/Firefox Developer Edition.app/Contents/MacOS/firefox".into();
        }
        ("safari-beta", _) => {
            binary = "Safari Technology Preview".into();
            driver = vec![
                "/Applications/Safari Technology Preview.app/Contents/MacOS/safaridriver".into(),
                "-p".into(),
                port,
            ];
        }
        _ => {}
    }
    if !binary.is_empty() && lane != "safari-beta" && !executable(Path::new(&binary)) {
        return Err(format!(
            "no browser at {binary} (docs/prerequisites.md, the low bar or the beta bar)"
        ));
    }
    if let Some(floor) = floor {
        at_floor(lane, floor, Path::new(&binary))?;
    }
    if lane.ends_with("-beta") && !driver.first().is_some_and(|program| runnable(program)) {
        return Err(format!(
            "no driver at {} (docs/prerequisites.md, the beta bar)",
            driver.first().map_or("", String::as_str)
        ));
    }
    Ok(Driven { driver, binary })
}

/// How long a WebDriverAgent's xcodebuild has to end after its TERM.
const WDA_STOP_WITHIN: Duration = Duration::from_secs(10);
/// How long it has to end after its KILL.
const WDA_KILL_WITHIN: Duration = Duration::from_secs(2);

/// The WebDriverAgent's xcodebuild Appium started for the Simulator
/// `udid` ended and waited for, up to 10 s, then killed: it would outlive
/// the driver and boot the Simulator again. Appium marks its own with an
/// argument.
pub fn stop_wda(udid: &str) {
    let pattern = format!("xcodebuild .*-destination id={udid} .*APPIUM_XCODEBUILD_WDA_MARKER");
    // Whether it ended within `within`.
    let gone_within = |within: Duration| {
        let until = Instant::now() + within;
        loop {
            if !steps::quiet("pgrep", &["-f", &pattern]) {
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
            thread::sleep(steps::TICK);
        }
    };
    if !steps::quiet("pkill", &["-f", &pattern]) || gone_within(WDA_STOP_WITHIN) {
        return;
    }
    steps::quiet("pkill", &["-KILL", "-f", &pattern]);
    gone_within(WDA_KILL_WITHIN);
}

/// Chrome for Testing's executable in its `chrome-<N>` folder.
pub(super) const CHROME_FOR_TESTING: &str =
    "chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing";

/// The highest `chrome-<N>` folder in `beta` that holds its browser, with
/// its N.
fn newest_chrome(beta: &Path) -> Option<(u32, PathBuf)> {
    std::fs::read_dir(beta)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let major = name.strip_prefix("chrome-")?.parse().ok()?;
            executable(&entry.path().join(CHROME_FOR_TESTING)).then(|| (major, entry.path()))
        })
        .max_by_key(|(major, _)| *major)
}

/// Chrome for Testing's newest version of the milestone `major`, from its
/// `latest-versions-per-milestone.json`.
fn milestone_version(json: &str, major: &str) -> Option<String> {
    let read: serde_json::Value = serde_json::from_str(json).ok()?;
    read.get("milestones")?
        .get(major)?
        .get("version")?
        .as_str()
        .map(str::to_owned)
}

pub fn chromedriver_zip(version: &str) -> String {
    format!(
        "https://storage.googleapis.com/chrome-for-testing-public/{version}/mac-arm64/chromedriver-mac-arm64.zip"
    )
}

pub fn msedgedriver_zip(version: &str) -> String {
    format!("https://msedgedriver.microsoft.com/{version}/edgedriver_mac64_m1.zip")
}

const MILESTONES: &str =
    "https://googlechromelabs.github.io/chrome-for-testing/latest-versions-per-milestone.json";

/// The body at `url` into `to`, a 2xx alone, over https alone, a redirect
/// too, however long it takes while it comes: given up where it stands still
/// for a minute (under 1000 bytes a second), or answers nothing in half of
/// one.
pub fn fetched(url: &str, to: &Path) -> Result<(), String> {
    let mut curl = steps::command("curl");
    curl.args(["-sfL", "--proto", "=https", "--connect-timeout", "30"])
        .args(["--speed-limit", "1000", "--speed-time", "60", "-o"])
        .arg(to)
        .arg(url)
        .stdin(Stdio::null());
    match steps::run(&mut curl, None) {
        Ok(steps::Outcome::Exited(status)) if status.success() => Ok(()),
        Ok(outcome) => Err(format!("{url}: curl ended ({})", outcome.code())),
        Err(error) => Err(format!("{url}: {error:#}")),
    }
}

/// The text at `url`, through a file in `folder`, or curl's own reason.
pub fn text_at(url: &str, folder: &Path) -> Result<String, String> {
    std::fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let file = folder.join(format!("answer-{}.json", std::process::id()));
    let text = fetched(url, &file).map(|()| crate::nextest::read(&file));
    let _ = std::fs::remove_file(&file);
    text
}

/// Chrome for Testing's newest version of the milestone `major`, its list
/// fetched through `folder`.
pub fn milestone(major: &str, folder: &Path) -> Result<String, String> {
    milestone_version(&text_at(MILESTONES, folder)?, major)
        .ok_or_else(|| format!("no Chrome for Testing {major} in {MILESTONES}"))
}

/// The folder `into` made by `fill` beside it, then put in its place once
/// whole: one cut short leaves nothing that reads as there.
pub fn made_whole(
    into: &Path,
    fill: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("{}: {error}", into.display());
    let name = into.file_name().unwrap_or_default().to_string_lossy();
    let part = into.with_file_name(format!(".{name}.{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&part);
    let made = std::fs::create_dir_all(&part)
        .map_err(failed)
        .and_then(|()| fill(&part))
        .and_then(|()| {
            if into.exists() {
                std::fs::remove_dir_all(into).map_err(failed)?;
            }
            std::fs::rename(&part, into).map_err(failed)
        });
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&part);
    }
    made
}

/// A zip unpacked into `into`, its files' modes kept (a driver runs).
pub fn unzip_into(zip: &Path, into: &Path) -> Result<(), String> {
    std::fs::create_dir_all(into).map_err(|error| format!("{}: {error}", into.display()))?;
    let mut unzip = steps::command("unzip");
    unzip
        .args(["-q", "-o"])
        .arg(zip)
        .arg("-d")
        .arg(into)
        .stdin(Stdio::null());
    match steps::run(&mut unzip, None) {
        Ok(steps::Outcome::Exited(status)) if status.success() => Ok(()),
        Ok(outcome) => Err(format!(
            "{} not unzipped ({})",
            zip.display(),
            outcome.code()
        )),
        Err(error) => Err(format!("{} not unzipped: {error:#}", zip.display())),
    }
}

/// A driver unzipped from `url` into `into`, each lane's own download.
fn fetch_driver(url: &str, into: &Path) -> Result<(), String> {
    eprintln!("fetching {url}");
    std::fs::create_dir_all(into).map_err(|error| format!("{}: {error}", into.display()))?;
    let zip = into.join(format!("download-{}.zip", std::process::id()));
    let unzipped = fetched(url, &zip).and_then(|()| unzip_into(&zip, into));
    let _ = std::fs::remove_file(&zip);
    unzipped
}

/// chromedriver for Chrome's major version into `into`; a failure said,
/// the lane going on to find its driver missing.
pub fn fetch_chromedriver(major: &str, into: &Path) -> bool {
    milestone(major, into)
        .and_then(|version| fetch_driver(&chromedriver_zip(&version), into))
        .map_err(|why| eprintln!("chromedriver {major} not fetched: {why}"))
        .is_ok()
}

/// msedgedriver for Edge's version into `into`, from Microsoft.
fn fetch_msedgedriver(version: &str, into: &Path) {
    if let Err(why) = fetch_driver(&msedgedriver_zip(version), into) {
        eprintln!("msedgedriver {version} not fetched: {why}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browsers_major_version_is_read_from_what_it_says() {
        assert_eq!(
            parse_major("Google Chrome for Testing 124.0.6367.207 "),
            Some(124)
        );
        assert_eq!(parse_major("Mozilla Firefox 128.0.3"), Some(128));
        assert_eq!(parse_major("ChromeDriver 131.0.6778.85 (abc)"), Some(131));
        assert_eq!(parse_major(""), None);
        assert_eq!(parse_major("no version"), None);
    }

    /// A site that would answer 200 over plain http, never asked.
    #[test]
    fn a_download_is_https_alone() {
        use std::io::Write;
        let site = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let url = format!("http://{}/a.zip", site.local_addr().expect("its address"));
        std::thread::spawn(move || {
            for asked in site.incoming().flatten() {
                let mut asked = asked;
                let _ = asked.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            }
        });
        let to = std::env::temp_dir().join(format!("https-test-{}", std::process::id()));
        let done = fetched(&url, &to);
        let kept = to.exists();
        let _ = std::fs::remove_file(&to);
        assert_eq!(done, Err(format!("{url}: curl ended (1)")));
        assert!(!kept);
    }

    #[test]
    fn a_folder_is_there_whole_or_not_at_all() {
        let folder = std::env::temp_dir().join(format!("whole-test-{}", std::process::id()));
        let into = folder.join("chrome-147");
        let filled = |text: &'static str, end: Result<(), String>| {
            made_whole(&into, |part| {
                std::fs::write(part.join("file"), text).expect("a file");
                end
            })
        };
        assert_eq!(filled("half", Err("cut".to_owned())), Err("cut".to_owned()));
        assert!(!into.exists());
        for text in ["whole", "again"] {
            assert_eq!(filled(text, Ok(())), Ok(()));
            let read = std::fs::read_to_string(into.join("file")).expect("the file");
            assert_eq!(read, text);
        }
        // Without its browser it is no Chrome, however new.
        assert_eq!(newest_chrome(&folder), None);
        let binary = folder.join("chrome-146").join(CHROME_FOR_TESTING);
        std::fs::create_dir_all(binary.parent().expect("its folder")).expect("folder");
        std::fs::write(&binary, "").expect("the browser");
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).expect("mode");
        assert_eq!(
            newest_chrome(&folder),
            Some((146, folder.join("chrome-146")))
        );
        let left = std::fs::read_dir(&folder).expect("the folder").count();
        std::fs::remove_dir_all(&folder).expect("removed");
        assert_eq!(left, 2, "a part left behind");
    }

    #[test]
    fn a_browser_that_says_nothing_is_of_no_version() {
        assert_eq!(
            at_floor("firefox-low", 128, Path::new("/no/such/firefox")),
            Err(
                "the low bar's firefox-low is of no version, not 128 (docs/prerequisites.md, the low bar)"
                    .to_owned()
            )
        );
    }

    #[test]
    fn a_milestones_driver_is_named_by_its_newest_version() {
        let json = r#"{"milestones":{"124":{"version":"124.0.6367.207"}}}"#;
        let version = milestone_version(json, "124").expect("its version");
        assert_eq!(
            chromedriver_zip(&version),
            "https://storage.googleapis.com/chrome-for-testing-public/124.0.6367.207/mac-arm64/chromedriver-mac-arm64.zip"
        );
        assert_eq!(milestone_version(json, "125"), None);
        assert_eq!(milestone_version("not json", "124"), None);
    }

    /// A zip made by the Mac's own `zip`, unpacked with its driver runnable.
    #[test]
    fn a_drivers_zip_is_unpacked_runnable() {
        let at = std::env::temp_dir().join(format!("shared-ci-unzip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        let made = at.join("made/chromedriver-mac-arm64");
        std::fs::create_dir_all(&made).expect("a folder");
        std::fs::write(made.join("chromedriver"), "driver").expect("written");
        std::fs::set_permissions(
            made.join("chromedriver"),
            std::fs::Permissions::from_mode(0o755),
        )
        .expect("runnable");
        let zip = at.join("driver.zip");
        let zipped = std::process::Command::new("zip")
            .args(["-qr"])
            .arg(&zip)
            .arg("chromedriver-mac-arm64")
            .current_dir(at.join("made"))
            .status()
            .expect("zip runs");
        assert!(zipped.success());
        let into = at.join("into");
        unzip_into(&zip, &into).expect("unpacked");
        let driver = into.join("chromedriver-mac-arm64/chromedriver");
        assert_eq!(std::fs::read_to_string(&driver).expect("read"), "driver");
        assert!(executable(&driver));
        std::fs::write(at.join("no.zip"), "no zip").expect("written");
        assert!(unzip_into(&at.join("no.zip"), &into).is_err());
        let _ = std::fs::remove_dir_all(&at);
    }

    #[test]
    fn a_bare_driver_name_is_looked_up_on_the_path() {
        assert!(runnable("sh"));
        assert!(runnable("/bin/sh"));
        assert!(!runnable("no-such-driver-anywhere"));
        assert!(!runnable("./no-such-driver-anywhere"));
    }
}
