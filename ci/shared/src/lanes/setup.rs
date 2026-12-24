//! `setup`: this Mac readied for the project. Its toolchain checked: the
//! wasm32 target, cargo-leptos, sqlx-cli and Node, each where the settings
//! need it. Then the lanes the settings name, where they have any. The low
//! bar's browsers at their floors and the beta Chrome are fetched where
//! missing, each into the folder its lane reads (`E2E_LOW`, `E2E_BETA`, else
//! the Mac's caches): Chrome for Testing with its chromedriver, Firefox
//! from Mozilla's releases. The beta apps, each emulator's AVD and each
//! Simulator are checked, not made (their images are the maintainer's
//! choice), and Appium's driver for each kind of device its lanes drive:
//! a missing one is named with how it is made.

use std::{path::Path, process::Stdio};

use crate::{Device, Lanes, Settings, steps};

use super::{devices, drivers};

/// Chrome for Testing's channels' newest good versions.
const CHANNELS: &str =
    "https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions.json";

/// Every Firefox release, by its version.
const FIREFOXES: &str = "https://product-details.mozilla.org/1.0/firefox.json";

/// codesign's requirement: Mozilla's own team, by Apple's certificate.
/// Chrome for Testing carries no vendor's signature to hold it to.
const MOZILLAS: &str = r#"-R=anchor apple generic and certificate leaf[subject.OU] = "43AQ936H96""#;

/// The beta lanes' apps, each by its cask.
const BETA_APPS: [(&str, &str, &str); 3] = [
    (
        "edge-beta",
        "/Applications/Microsoft Edge Beta.app",
        "microsoft-edge@beta",
    ),
    (
        "firefox-beta",
        "/Applications/Firefox Developer Edition.app",
        "firefox@developer-edition",
    ),
    (
        "safari-beta",
        "/Applications/Safari Technology Preview.app",
        "safari-technology-preview",
    ),
];

/// cargo-leptos as every project holds it (docs/decisions.md).
const CARGO_LEPTOS: &str = "0.3.13";

/// sqlx-cli where the project prepares its queries' cache.
const SQLX_CLI: &str = "0.9.1";

/// Node's oldest major the lint runs on.
const NODE_FLOOR: u32 = 24;

/// The word: the toolchain checked, then the lanes' browsers and devices
/// where the settings have lanes; 0 with everything there, 1 where
/// something is missing or not fetched, 130 stopped.
pub fn setup(settings: &Settings) -> u8 {
    let mut missing = 0;
    let mut said = |what: String, ok: bool| {
        println!("{} {what}", if ok { "ok     " } else { "missing" });
        if !ok {
            missing += 1;
        }
    };
    for (what, ok) in toolchain(settings, &|program, args| {
        steps::command(program)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
    }) {
        said(what, ok);
    }
    if let Some(lanes) = settings.lanes {
        lanes_ready(&lanes, &mut said);
    }
    // A stop is no tool missing.
    if steps::stopped() {
        return 130;
    }
    u8::from(missing > 0)
}

/// The toolchain's lines: the wasm32 target and cargo-leptos at its
/// version where the project has a front end (`release`), sqlx-cli where
/// it prepares (`prepare`), Node from its floor where it has npm; each
/// missing one with how it is had. `ran` is a program's output, `None`
/// where it failed.
fn toolchain(
    settings: &Settings,
    ran: &dyn Fn(&str, &[&str]) -> Option<String>,
) -> Vec<(String, bool)> {
    let version =
        |out: Option<String>| out.and_then(|out| out.split_whitespace().last().map(str::to_owned));
    let mut lines = Vec::new();
    if settings.release.is_some() {
        let targets = ran("rustup", &["target", "list", "--installed"]).unwrap_or_default();
        let there = targets
            .lines()
            .any(|line| line.trim() == "wasm32-unknown-unknown");
        let how = if there {
            ""
        } else {
            ": rustup target add wasm32-unknown-unknown"
        };
        lines.push((format!("wasm32-unknown-unknown{how}"), there));
        let found = version(ran("cargo", &["leptos", "--version"]));
        let there = found.as_deref() == Some(CARGO_LEPTOS);
        lines.push((
            with_found("cargo-leptos", CARGO_LEPTOS, found.as_deref(), there),
            there,
        ));
    }
    if settings.prepare.is_some() {
        let found = version(ran("cargo", &["sqlx", "--version"]));
        let there = found.as_deref() == Some(SQLX_CLI);
        lines.push((
            with_found("sqlx-cli", SQLX_CLI, found.as_deref(), there),
            there,
        ));
    }
    if settings.npm {
        let found = version(ran("node", &["--version"]));
        let major = found.as_deref().and_then(|found| {
            found
                .trim_start_matches('v')
                .split('.')
                .next()?
                .parse::<u32>()
                .ok()
        });
        let there = major.is_some_and(|major| major >= NODE_FLOOR);
        let found = found.unwrap_or_else(|| "none".to_owned());
        let how = if there {
            String::new()
        } else {
            format!(" (found {found}): brew install node")
        };
        lines.push((format!("node {NODE_FLOOR}+{how}"), there));
    }
    lines
}

/// A tool's line: its version, and where it is not that, what was found
/// and the prerequisites to follow.
fn with_found(tool: &str, wanted: &str, found: Option<&str>, there: bool) -> String {
    if there {
        format!("{tool} {wanted}")
    } else {
        format!(
            "{tool} {wanted} (found {}): docs/prerequisites.md",
            found.unwrap_or("none")
        )
    }
}

/// The lanes' browsers fetched where missing, their apps and devices
/// checked, each a line.
fn lanes_ready(lanes: &Lanes, said: &mut dyn FnMut(String, bool)) {
    let low = drivers::cache("E2E_LOW", "e2e-floor");
    let beta = drivers::cache("E2E_BETA", "e2e-beta");
    let has = |lane: &str| lanes.table.iter().any(|(name, _)| *name == lane);
    for (lane, floor) in lanes.floors {
        let fetched = match *lane {
            "chrome-low" => chrome(&low, &floor.to_string(), None),
            "firefox-low" => firefox(&low, *floor),
            _ => continue,
        };
        said(format!("{lane} {floor} in {}", low.display()), fetched);
    }
    if has("chrome-beta") {
        said(
            format!("chrome-beta in {}", beta.display()),
            chrome_beta(&beta),
        );
    }
    for (lane, app, cask) in BETA_APPS {
        if has(lane) {
            let there = Path::new(app).is_dir();
            let how = if there {
                String::new()
            } else {
                format!(": brew install --cask {cask}")
            };
            said(format!("{lane} {app}{how}"), there);
        }
    }
    let listed = steps::command("xcrun")
        .args(["simctl", "list", "devices", "-j"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default();
    let mut seen: Vec<String> = Vec::new();
    for (lane, device) in lanes.devices {
        match device {
            Device::Emulator { avd, .. } if !seen.iter().any(|name| name == avd) => {
                seen.push((*avd).to_owned());
                let there = devices::avd_exists(avd).unwrap_or(false);
                let how = if there {
                    ""
                } else {
                    ": avdmanager create avd (docs/prerequisites.md)"
                };
                said(format!("AVD {avd}{how}"), there);
            }
            // On the iOS its lane boots: the same name on another is not it.
            Device::Simulator { name, .. } => {
                let runtime = match devices::use_of(lanes, lane) {
                    Ok(used) => devices::runtime_of(lanes, used),
                    Err(why) => {
                        said(why, false);
                        continue;
                    }
                };
                let simulator = format!("{name} on iOS {runtime}");
                if seen.contains(&simulator) {
                    continue;
                }
                let there = devices::simulator_on(&listed, &runtime, name).is_some();
                let how = if there {
                    ""
                } else {
                    ": xcrun simctl create (docs/prerequisites.md)"
                };
                said(format!("Simulator {simulator}{how}"), there);
                seen.push(simulator);
            }
            Device::Emulator { .. } => {}
        }
    }
    let wanted = appium_drivers(lanes);
    if !wanted.is_empty() {
        let listed = steps::command("appium")
            .args(["driver", "list", "--installed", "--json"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default();
        let installed = installed_drivers(&listed);
        for driver in wanted {
            let there = installed.iter().any(|name| name == driver);
            let how = if there {
                String::new()
            } else {
                format!(": appium driver install {driver} (docs/prerequisites.md)")
            };
            said(format!("Appium's {driver} driver{how}"), there);
        }
    }
}

/// The Appium drivers the `appium` lanes need: XCUITest for a Simulator's,
/// UiAutomator2 for an emulator's.
fn appium_drivers(lanes: &Lanes) -> Vec<&'static str> {
    let mut wanted = Vec::new();
    for lane in lanes.appium {
        let driver = match lanes.devices.iter().find(|(name, _)| name == lane) {
            Some((_, Device::Simulator { .. })) => "xcuitest",
            Some((_, Device::Emulator { .. })) => "uiautomator2",
            None => continue,
        };
        if !wanted.contains(&driver) {
            wanted.push(driver);
        }
    }
    wanted
}

/// The drivers Appium's installed list names, from its JSON.
fn installed_drivers(json: &str) -> Vec<String> {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|read| {
            read.as_object()
                .map(|drivers| drivers.keys().cloned().collect())
        })
        .unwrap_or_default()
}

/// Chrome for Testing and its chromedriver of the milestone `major` into
/// `folder`, where either is missing: whether both are there.
fn chrome(folder: &Path, major: &str, version: Option<String>) -> bool {
    let browser = folder.join(format!("chrome-{major}"));
    let binary = browser.join(drivers::CHROME_FOR_TESTING);
    let driver_folder = folder.join(format!("chromedriver-{major}"));
    let driver = driver_folder.join("chromedriver-mac-arm64/chromedriver");
    if !drivers::executable(&binary) {
        let version = match version.map_or_else(|| drivers::milestone(major, folder), Ok) {
            Ok(version) => version,
            Err(why) => {
                eprintln!("Chrome for Testing {major}: {why}");
                return false;
            }
        };
        let url = format!(
            "https://storage.googleapis.com/chrome-for-testing-public/{version}/mac-arm64/chrome-mac-arm64.zip"
        );
        if let Err(why) = unpacked(&url, folder, &browser) {
            eprintln!("Chrome for Testing {major}: {why}");
            return false;
        }
    }
    if !drivers::executable(&driver) {
        drivers::fetch_chromedriver(major, &driver_folder);
    }
    drivers::executable(&binary) && drivers::executable(&driver)
}

/// The newest good Chrome Beta into `folder` where its major is missing.
fn chrome_beta(folder: &Path) -> bool {
    let found = drivers::text_at(CHANNELS, folder)
        .and_then(|json| beta_version(&json).ok_or_else(|| format!("no version in {CHANNELS}")));
    let version = match found {
        Ok(version) => version,
        Err(why) => {
            eprintln!("Chrome Beta: {why}");
            return false;
        }
    };
    let major = version.split('.').next().unwrap_or_default().to_owned();
    chrome(folder, &major, Some(version))
}

/// Firefox at its floor's newest release into `folder` where missing.
fn firefox(folder: &Path, floor: u32) -> bool {
    let into = folder.join(format!("firefox-{floor}"));
    if drivers::executable(&into.join("Firefox.app/Contents/MacOS/firefox")) {
        return true;
    }
    let found = drivers::text_at(FIREFOXES, folder).and_then(|json| {
        firefox_version(&json, floor).ok_or_else(|| format!("no release in {FIREFOXES}"))
    });
    let version = match found {
        Ok(version) => version,
        Err(why) => {
            eprintln!("Firefox {floor}: {why}");
            return false;
        }
    };
    let dmg = folder.join(format!("firefox-{floor}-{}.dmg", std::process::id()));
    let url = format!(
        "https://ftp.mozilla.org/pub/firefox/releases/{version}/mac/en-US/Firefox%20{version}.dmg"
    );
    let mount = std::env::temp_dir().join(format!("shared-ci-firefox-{}", std::process::id()));
    let copied = drivers::fetched(&url, &dmg).and_then(|()| {
        steps::must(
            steps::command("hdiutil")
                .args(["attach", "-nobrowse", "-quiet", "-mountpoint"])
                .arg(&mount)
                .arg(&dmg),
        )?;
        let copy = drivers::made_whole(&into, |part| {
            let mut cp = steps::command("cp");
            cp.arg("-R").arg(mount.join("Firefox.app")).arg(part);
            steps::must(&mut cp)?;
            let mut codesign = steps::command("codesign");
            codesign
                .args(["--verify", "--deep", "--strict", MOZILLAS])
                .arg(part.join("Firefox.app"));
            steps::must(&mut codesign)
                .map(drop)
                .map_err(|why| match why.as_str() {
                    steps::STOPPED => why,
                    _ => format!("not signed by Mozilla: {why}"),
                })
        });
        // Let go after a stop too, when no step starts.
        steps::quiet(
            "hdiutil",
            &["detach", "-quiet", &mount.display().to_string()],
        );
        copy
    });
    let _ = std::fs::remove_file(&dmg);
    if let Err(why) = copied {
        eprintln!("Firefox {version}: {why}");
        return false;
    }
    true
}

/// A zip at `url` unpacked into `into` by `ditto`, which keeps the app's
/// links (`unzip` can lose them), through a download in `folder`.
fn unpacked(url: &str, folder: &Path, into: &Path) -> Result<(), String> {
    eprintln!("fetching {url}");
    std::fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let zip = folder.join(format!("download-{}.zip", std::process::id()));
    let done = drivers::fetched(url, &zip).and_then(|()| {
        drivers::made_whole(into, |part| {
            let mut ditto = steps::command("ditto");
            ditto.args(["-x", "-k"]).arg(&zip).arg(part);
            steps::must(&mut ditto).map(drop)
        })
    });
    let _ = std::fs::remove_file(&zip);
    done
}

/// Chrome for Testing's Beta version, from its channels' JSON.
fn beta_version(json: &str) -> Option<String> {
    let read: serde_json::Value = serde_json::from_str(json).ok()?;
    read.get("channels")?
        .get("Beta")?
        .get("version")?
        .as_str()
        .map(str::to_owned)
}

/// The newest Firefox release of the major `floor`, betas and ESRs left
/// out, from Mozilla's product details: by each release's name, since an
/// ESR's `version` there says no `esr`.
fn firefox_version(json: &str, floor: u32) -> Option<String> {
    let read: serde_json::Value = serde_json::from_str(json).ok()?;
    read.get("releases")?
        .as_object()?
        .keys()
        .filter_map(|name| name.strip_prefix("firefox-"))
        .filter_map(|version| {
            let numbers: Vec<u32> = version
                .split('.')
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            (numbers.first() == Some(&floor)).then(|| (numbers, version.to_owned()))
        })
        .max()
        .map(|(_, version)| version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_floors_firefox_is_its_newest_release_and_no_esr() {
        let json = r#"{"releases": {
            "firefox-128.0": {"version": "128.0"},
            "firefox-128.0.3": {"version": "128.0.3"},
            "firefox-128.0esr": {"version": "128.0"},
            "firefox-128.14.0esr": {"version": "128.14.0"},
            "firefox-128.0b5": {"version": "128.0b5"},
            "firefox-129.0": {"version": "129.0"}
        }}"#;
        assert_eq!(firefox_version(json, 128).as_deref(), Some("128.0.3"));
        assert_eq!(firefox_version(json, 127), None);
    }

    #[test]
    fn appiums_installed_drivers_are_read_from_its_list() {
        let json = r#"{"xcuitest": {"version": "13.8.5"}, "uiautomator2": {"version": "10.7.0"}}"#;
        let mut found = installed_drivers(json);
        found.sort();
        assert_eq!(found, ["uiautomator2", "xcuitest"]);
        assert!(installed_drivers("").is_empty());
    }

    #[test]
    fn chrome_betas_version_is_its_channels() {
        let json = r#"{"channels": {"Stable": {"version": "146.0.1.2"}, "Beta": {"version": "147.0.7.8"}}}"#;
        assert_eq!(beta_version(json).as_deref(), Some("147.0.7.8"));
        assert_eq!(beta_version("{}"), None);
    }
}
