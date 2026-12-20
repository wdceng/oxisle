//! A lane's name read against the project's table: its top-bar twin, its
//! number and ports, its device, whether the project's own command runs it,
//! and the lanes running beside it that refuse it.

use crate::{AppLane, Device, LanePorts, Lanes};

/// A lane's name read apart.
#[derive(Debug, PartialEq, Eq)]
pub struct Named<'a> {
    /// The name as given (`firefox-low`).
    pub lane: &'a str,
    /// Its top-bar twin's name (`firefox`).
    pub kind: &'a str,
    /// Its number in the table.
    pub number: u16,
}

/// `lane` read against the table, or the refusal naming the table's lanes.
pub fn named<'a>(lanes: &Lanes, lane: &'a str) -> Result<Named<'a>, String> {
    let number = lanes
        .table
        .iter()
        .find(|(name, _)| *name == lane)
        .map(|(_, number)| *number)
        .ok_or_else(|| {
            let names: Vec<&str> = lanes.table.iter().map(|(name, _)| *name).collect();
            format!("unknown lane: {lane} (the lanes: {})", names.join(", "))
        })?;
    let twin = lane.strip_suffix("-low").unwrap_or(lane);
    let kind = twin.strip_suffix("-beta").unwrap_or(twin);
    Ok(Named { lane, kind, number })
}

/// A lane's ports, its number on from each kind's first.
pub fn ports(lanes: &Lanes, named: &Named) -> LanePorts {
    let first = lanes.first_ports;
    let n = named.number;
    LanePorts {
        site: first.site + n,
        smtp: first.smtp + n,
        web: first.web + n,
        driver: first.driver + n,
        wda: first.wda + n,
    }
}

/// A lane's device by the name its variable gives, or its own.
#[derive(Debug, PartialEq, Eq)]
pub enum Given {
    Simulator(String),
    Emulator { avd: String, port: u16 },
}

/// `variable`'s value, or `own` where it is unset or empty.
pub fn given(variable: &str, own: &str) -> String {
    set(variable).unwrap_or_else(|| own.to_owned())
}

/// `variable`'s value, or `None` where it is unset or empty.
pub fn set(variable: &str) -> Option<String> {
    std::env::var(variable)
        .ok()
        .filter(|value| !value.is_empty())
}

/// The device a lane starts, or `None`.
pub fn device(lanes: &Lanes, lane: &str) -> Option<Given> {
    lanes
        .devices
        .iter()
        .find(|(name, _)| *name == lane)
        .map(|(_, device)| match *device {
            Device::Simulator { name, variable } => Given::Simulator(given(variable, name)),
            Device::Emulator {
                avd,
                variable,
                port,
            } => Given::Emulator {
                avd: given(variable, avd),
                port,
            },
        })
}

/// Whether the project's own command runs the lane: one of its own lanes,
/// never an app lane, which shared CI runs.
pub fn own(lanes: &Lanes, lane: &str) -> bool {
    lanes.own_lanes.contains(&lane) && app(lanes, lane).is_none()
}

/// The app lane `lane`'s settings; `None` for a lane not in `apps`.
pub fn app(lanes: &Lanes, lane: &str) -> Option<&'static AppLane> {
    lanes.apps.iter().find(|app| app.lane == lane)
}

/// An app lane's kind and system (`app-ios-27`: `app-ios`, 27); `None` for
/// a lane not in `apps`, or one whose name ends with no number.
pub fn app_lane(lanes: &Lanes, lane: &str) -> Option<(&'static str, u32)> {
    kind_and_system(app(lanes, lane)?.lane)
}

/// A lane's name split at its last `-` where all after it is digits.
pub fn kind_and_system(lane: &str) -> Option<(&str, u32)> {
    let (kind, number) = lane.rsplit_once('-')?;
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((kind, number.parse().ok()?))
}

/// A lane that runs alone, none beside it, and none beside one: `running`
/// the names `lanes-running` says, the scan's too.
pub fn beside(lanes: &Lanes, lane: &str, running: &[String]) -> Result<(), String> {
    let listed = |names: Vec<&String>| {
        let mut names: Vec<&str> = names.into_iter().map(String::as_str).collect();
        names.sort_unstable();
        names.dedup();
        names.join(" ")
    };
    // The lanes and the scan running, a lane of `lane`'s own `beside`
    // group left out; a lock of a project's own (`app-ios`) is no lane.
    let together = |other: &str| {
        lanes
            .beside
            .iter()
            .any(|group| group.contains(&lane) && group.contains(&other))
    };
    let running: Vec<&String> = running
        .iter()
        .filter(|name| name.as_str() == "scan" || lanes.table.iter().any(|(each, _)| each == name))
        .filter(|name| !together(name))
        .collect();
    if lanes.alone.contains(&lane) && !running.is_empty() {
        return Err(format!(
            "{lane} runs alone: {} running in this repo",
            listed(running.clone())
        ));
    }
    let alone: Vec<&String> = running
        .into_iter()
        .filter(|name| lanes.alone.contains(&name.as_str()))
        .collect();
    if !alone.is_empty() {
        return Err(format!("no lane beside {}: it runs alone", listed(alone)));
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// An app lane `lane` of the module `app`.
    pub(in crate::lanes) const fn app(lane: &'static str) -> AppLane {
        AppLane {
            lane,
            module: "app",
            tests: None,
            release: &[],
        }
    }

    pub(in crate::lanes) const LANES: Lanes = Lanes {
        table: &[
            ("chrome", 0),
            ("firefox", 2),
            ("android", 6),
            ("firefox-low", 10),
            ("app-ios-27", 21),
            ("app-android-17", 20),
        ],
        first_ports: LanePorts {
            site: 3104,
            smtp: 1125,
            web: 8125,
            driver: 4444,
            wda: 8200,
        },
        devices: &[
            (
                "android",
                Device::Emulator {
                    avd: "android-phone",
                    variable: "SHARED_CI_TEST_NO_SUCH_AVD",
                    port: 5560,
                },
            ),
            (
                "app-ios-27",
                Device::Simulator {
                    name: "iPhone 18 Pro Max",
                    variable: "SHARED_CI_TEST_NO_SUCH_IPHONE",
                },
            ),
        ],
        alone: &["app-ios-27", "app-android-17"],
        beside: &[&["app-android-17", "app-ios-27"]],
        floors: &[],
        ios: ("27.3", "17.5"),
        android_low_chrome: 124,
        manifest: "e2e/Cargo.toml",
        boot_test: "test(=boot::the_lane_opens_its_home_page)",
        tests_filter: "not test(/^boot::/)",
        bars: &[],
        big_mac: &[],
        leftovers: &[],
        halves: &[],
        full: &[],
        appium: &[],
        apps: &[AppLane {
            lane: "app-android-17",
            module: "app",
            tests: None,
            release: &[],
        }],
        own_lanes: &["app-ios-27"],
        own_command: &["cargo", "lanes"],
    };

    #[test]
    fn a_lane_is_read_to_its_twin_and_number_and_an_unknown_one_refused() {
        assert_eq!(
            named(&LANES, "firefox-low"),
            Ok(Named {
                lane: "firefox-low",
                kind: "firefox",
                number: 10
            })
        );
        assert_eq!(
            named(&LANES, "ipad"),
            Err(
                "unknown lane: ipad (the lanes: chrome, firefox, android, firefox-low, app-ios-27, app-android-17)"
                    .to_owned()
            )
        );
    }

    #[test]
    fn a_lanes_ports_are_its_number_on() {
        let firefox = named(&LANES, "firefox").expect("a lane");
        assert_eq!(
            ports(&LANES, &firefox),
            LanePorts {
                site: 3106,
                smtp: 1127,
                web: 8127,
                driver: 4446,
                wda: 8202,
            }
        );
    }

    #[test]
    fn a_lanes_device_is_its_own_or_none() {
        assert_eq!(device(&LANES, "chrome"), None);
        assert_eq!(
            device(&LANES, "android"),
            Some(Given::Emulator {
                avd: "android-phone".to_owned(),
                port: 5560
            })
        );
        assert_eq!(
            device(&LANES, "app-ios-27"),
            Some(Given::Simulator("iPhone 18 Pro Max".to_owned()))
        );
    }

    #[test]
    fn an_app_lanes_system_is_its_names_number() {
        assert_eq!(
            app_lane(&LANES, "app-android-17"),
            Some(("app-android", 17))
        );
        assert_eq!(app_lane(&LANES, "app-ios-27"), None);
        assert_eq!(app_lane(&LANES, "android"), None);
        assert_eq!(kind_and_system("app-ios-+27"), None);
        assert_eq!(kind_and_system("app-"), None);
        assert_eq!(kind_and_system("app-ipad"), None);
    }

    #[test]
    fn an_own_lane_in_the_apps_is_shared_cis() {
        assert!(own(&LANES, "app-ios-27"));
        assert!(!own(&LANES, "app-android-17"));
        assert!(!own(&LANES, "firefox"));
        static APPS: [AppLane; 1] = [app("app-ios-27")];
        let lanes = Lanes {
            apps: &APPS,
            ..LANES
        };
        assert!(!own(&lanes, "app-ios-27"));
    }

    #[test]
    fn a_lane_that_runs_alone_has_none_beside_it() {
        let running = |names: &[&str]| {
            names
                .iter()
                .map(|&name| name.to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            beside(
                &LANES,
                "app-ios-27",
                &running(&["firefox", "scan", "firefox"])
            ),
            Err("app-ios-27 runs alone: firefox scan running in this repo".to_owned())
        );
        assert_eq!(
            beside(&LANES, "chrome", &running(&["app-ios-27"])),
            Err("no lane beside app-ios-27: it runs alone".to_owned())
        );
        assert_eq!(
            beside(&LANES, "chrome", &running(&["firefox", "scan"])),
            Ok(())
        );
        assert_eq!(beside(&LANES, "app-ios-27", &[]), Ok(()));
        // Two app lanes of one group beside each other, a project's own
        // lock no lane; a browser lane still refused beside either.
        assert_eq!(
            beside(
                &LANES,
                "app-ios-27",
                &running(&["app-android-17", "app-android"])
            ),
            Ok(())
        );
        assert_eq!(
            beside(&LANES, "app-android-17", &running(&["app-ios-27"])),
            Ok(())
        );
        assert_eq!(
            beside(
                &LANES,
                "app-ios-27",
                &running(&["app-android-17", "firefox"])
            ),
            Err("app-ios-27 runs alone: firefox running in this repo".to_owned())
        );
    }
}
