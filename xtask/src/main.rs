//! This project's CI: its settings, then shared CI's copy at the hash in
//! xtask/pin (`cargo xtask <word>`; shared CI's `Settings` says what each
//! setting is). Its own words, before shared CI's: shared CI's copy
//! brought at a hash (`pin`), the Linux app built in Docker (`linux`). The
//! iPhone's icons without an alpha channel are shared CI's (`opaque`).

mod linux;
mod pin;

use shared_ci::{
    Admin, AppLane, Battery, Device, Forged, LanePorts, Lanes, Prepare, Release, Scan, Screens,
    Settings, SignIn, Site, Tauri, Units,
};
use std::process::ExitCode;

// The families' lanes, the devices first, each family longest first: a
// device boots slower beside lanes already running.
const DESKTOP: &[&str] = &["firefox", "safari", "chrome", "edge"];
const PHONES: &[&str] = &["android", "iphone"];
const MAIN: &[&str] = &["android", "iphone", "firefox", "safari", "chrome", "edge"];
const TABLETS: &[&str] = &["android-tablet", "ipad-air"];
const LOW_MAIN: &[&str] = &["android-low", "iphone-low", "firefox-low", "chrome-low"];
const LOW_TABLETS: &[&str] = &["android-tablet-low", "ipad-air-low"];
const BETA: &[&str] = &["firefox-beta", "safari-beta", "chrome-beta", "edge-beta"];
// Every top lane at once on a test machine with 48 GB or more.
const ALL_AT_ONCE: &[&str] = &[
    "android-tablet",
    "android",
    "iphone",
    "ipad-air",
    "firefox",
    "safari",
    "chrome",
    "edge",
];
// The apps' lanes, alone but for `beside`.
const APPS: &[&str] = &["app-android-17", "app-ios-27", "app-ipad-27"];
// A release build's starts and the site from the start page, on each app.
const RELEASE: [&str; 2] = [
    "the_app_starts_over_its_last_build_and_fresh",
    "the_app_opens_the_site_from_its_start_page",
];
// Android's release adds what R8 could break: the opener, the in-page
// scripts' JNI call (the bars' room, the bold text), the renderer's guard
// and Back (proguard-rules.pro).
const ANDROID_RELEASE: &[&str] = &[
    RELEASE[0],
    RELEASE[1],
    "another_sites_link_goes_to_the_system_and_the_app_stays",
    "the_page_stays_clear_of_the_bars",
    "a_bold_text_change_keeps_the_page",
    "the_app_survives_its_renderers_crash",
    "back_goes_to_the_page_before_then_the_app_to_the_background",
];
// iOS's release adds the opener's link to Safari.
const IOS_RELEASE: &[&str] = &[
    RELEASE[0],
    RELEASE[1],
    "another_sites_link_goes_to_safari_and_the_app_stays",
];
// A full run's halves (E2E_MAC): the test machine's (m1) side by side, no
// emulator among them; the development Mac's (m5) emulators one at a time.
const M1_HIGH: &[&str] = &["iphone", "ipad-air", "firefox", "safari", "chrome", "edge"];
const M1_LOW: &[&str] = &["iphone-low", "ipad-air-low", "firefox-low", "chrome-low"];
const M5_HIGH: &[&[&str]] = &[&["android"], &["android-tablet"]];
const M5_LOW: &[&[&str]] = &[&["android-low"], &["android-tablet-low"]];
/// The scan's Mailpit, SMTP and web, between the lanes' ports; `sign-in`
/// reads its mails there.
pub const SCAN_MAIL: (u16, u16) = (1121, 8121);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.split_first().map(|(word, rest)| (word.as_str(), rest)) {
        Some(("pin", rest)) => return pin::run(rest),
        Some(("linux", rest)) => return linux::run(rest),
        _ => {}
    }
    shared_ci::main(Settings {
        name: "oxisle",
        log_mac: "M1",
        log: "Developer/oxisle-ci-results.log",
        run_mac: "M1",
        lane: Some("chrome"),
        lane_command: &["cargo", "xtask", "lane"],
        app: Some("src-tauri"),
        app_sources: &["docs/prerequisites.md"],
        run_repo: "Developer/oxisle-ci-suite",
        run_origin: Some("m1:Developer/oxisle-ci"),
        remote: "origin",
        main: "main",
        check_target: "target/claude",
        wasm_features: Some("hydrate"),
        wasm_packages: &[],
        wasm_tests: &[],
        e2e: Some("e2e"),
        lint_paths: &[
            "*.js",
            "*.mjs",
            "*.cjs",
            "*.json",
            "*.jsonc",
            "*.css",
            "*.d.ts",
            ".prettierrc",
            ".prettierignore",
        ],
        shellcheck_skip: &[],
        browser_paths: &[
            "src/islands.rs",
            "src/islands/*",
            "src/views/*",
            "src/render.rs",
            "public/*",
            "style/*",
            "e2e/*",
        ],
        battery: Battery::Wait,
        carry_paths: &["*.md", "docs/*", ".claude/*"],
        npm: true,
        locks: &[
            "Cargo.lock",
            "src-tauri/Cargo.lock",
            "e2e/Cargo.lock",
            "xtask/Cargo.lock",
        ],
        prepare: Some(Prepare {
            database: "app_development.sqlite",
            migrations: "migration/src",
        }),
        site: Some(Site {
            binary: "app",
            database: "app_e2e.sqlite",
            health: "/_ping",
            // `--split`: the real lazy path. The harness's own unit tests,
            // which no lane's filter takes, stop a broken harness first.
            build: &[
                &["cargo", "leptos", "build", "--split"],
                &[
                    "cargo",
                    "test",
                    "--manifest-path",
                    "e2e/Cargo.toml",
                    "--no-run",
                ],
                &[
                    "cargo",
                    "test",
                    "--manifest-path",
                    "e2e/Cargo.toml",
                    "--lib",
                ],
            ],
            seed: &[],
        }),
        // A lane's ports, each kind's first plus its number: the site
        // 5160+n, Mailpit 1100+n and 8100+n, the driver 9515+n, an iOS
        // app's WebDriverAgent 8200+n (its default 8100 is chrome's
        // Mailpit). 5 and 12 were the 13-inch iPad's; 21 is the scan's.
        lanes: Some(Lanes {
            table: &[
                ("chrome", 0),
                ("edge", 1),
                ("firefox", 2),
                ("safari", 3),
                ("iphone", 4),
                ("android", 6),
                ("android-tablet", 7),
                ("ipad-air", 8),
                ("chrome-low", 9),
                ("firefox-low", 10),
                ("iphone-low", 11),
                ("ipad-air-low", 13),
                ("android-low", 14),
                ("android-tablet-low", 15),
                ("chrome-beta", 16),
                ("edge-beta", 17),
                ("firefox-beta", 18),
                ("safari-beta", 19),
                ("app-android-17", 20),
                ("app-ios-27", 22),
                ("app-ipad-27", 23),
            ],
            first_ports: LanePorts {
                site: 5160,
                smtp: 1100,
                web: 8100,
                driver: 9515,
                wda: 8200,
            },
            devices: &[
                (
                    "iphone",
                    Device::Simulator {
                        name: "iPhone 18 Pro",
                        variable: "E2E_IPHONE",
                    },
                ),
                // Upright, as a Simulator boots: the middle layout.
                (
                    "ipad-air",
                    Device::Simulator {
                        name: "iPad Air 11-inch (M4)",
                        variable: "E2E_IPAD_AIR",
                    },
                ),
                (
                    "android",
                    Device::Emulator {
                        avd: "android-phone",
                        variable: "E2E_AVD_PHONE",
                        port: 5560,
                    },
                ),
                (
                    "android-tablet",
                    Device::Emulator {
                        avd: "android-tablet",
                        variable: "E2E_AVD_TABLET",
                        port: 5562,
                    },
                ),
                (
                    "iphone-low",
                    Device::Simulator {
                        name: "iPhone 15",
                        variable: "E2E_IPHONE_LOW",
                    },
                ),
                (
                    "ipad-air-low",
                    Device::Simulator {
                        name: "iPad Air 11-inch (M2)",
                        variable: "E2E_IPAD_AIR_LOW",
                    },
                ),
                (
                    "android-low",
                    Device::Emulator {
                        avd: "android-phone-low",
                        variable: "E2E_AVD_PHONE_LOW",
                        port: 5564,
                    },
                ),
                (
                    "android-tablet-low",
                    Device::Emulator {
                        avd: "android-tablet-low",
                        variable: "E2E_AVD_TABLET_LOW",
                        port: 5566,
                    },
                ),
                // The apps' own: the Play image's
                // emulator, a Simulator each beside the browsers' lanes'.
                (
                    "app-android-17",
                    Device::Emulator {
                        avd: "android-phone-full",
                        variable: "E2E_AVD_APP",
                        port: 5570,
                    },
                ),
                (
                    "app-ios-27",
                    Device::Simulator {
                        name: "iPhone 18 Pro Max",
                        variable: "E2E_IPHONE_APP",
                    },
                ),
                (
                    "app-ipad-27",
                    Device::Simulator {
                        name: "iPad Pro 11-inch (M5)",
                        variable: "E2E_IPAD_APP",
                    },
                ),
            ],
            alone: APPS,
            // Android's app lane beside one iOS app lane at a time, each
            // app built in its turn; the iPhone's and the iPad's apart.
            beside: &[
                &["app-android-17", "app-ios-27"],
                &["app-android-17", "app-ipad-27"],
            ],
            floors: &[("chrome-low", 124), ("firefox-low", 128)],
            ios: ("27.3", "17.5"),
            android_low_chrome: 124,
            manifest: "e2e/Cargo.toml",
            boot_test: "test(=boot::the_lane_opens_its_home_page)",
            tests_filter: "not test(/^boot::/) and not test(/^app::/) and not test(/^app_ios::/)",
            // `all` is `high`'s old name, kept.
            bars: &[
                ("desktop", &[DESKTOP]),
                ("phones", &[PHONES]),
                ("main", &[MAIN]),
                ("tablets", &[TABLETS]),
                ("high", &[MAIN, TABLETS]),
                ("all", &[MAIN, TABLETS]),
                ("low", &[LOW_MAIN, LOW_TABLETS]),
                ("beta", &[BETA]),
                (
                    "apps",
                    &[&["app-android-17", "app-ios-27"], &["app-ipad-27"]],
                ),
            ],
            big_mac: &[("high", &[ALL_AT_ONCE]), ("all", &[ALL_AT_ONCE])],
            leftovers: &[],
            halves: &[
                ("high", "m1", &[M1_HIGH]),
                ("all", "m1", &[M1_HIGH]),
                ("low", "m1", &[M1_LOW]),
                ("high", "m5", M5_HIGH),
                ("all", "m5", M5_HIGH),
                ("low", "m5", M5_LOW),
            ],
            full: &[
                ("m1", &[("high", true), ("low", true), ("beta", false)]),
                ("m5", &[("high", true), ("low", true), ("apps", false)]),
            ],
            // The browser lanes' Simulators keep safaridriver; the iOS
            // apps' are driven through Appium.
            appium: &["app-ios-27", "app-ipad-27"],
            apps: &[
                AppLane {
                    lane: "app-android-17",
                    module: "app",
                    tests: None,
                    release: ANDROID_RELEASE,
                },
                AppLane {
                    lane: "app-ios-27",
                    module: "app_ios",
                    tests: None,
                    release: IOS_RELEASE,
                },
                AppLane {
                    lane: "app-ipad-27",
                    module: "app_ios",
                    tests: None,
                    release: IOS_RELEASE,
                },
            ],
        }),
        // No site capability; the store pictures' emulators beside the
        // lanes' console ports.
        tauri: Some(Tauri {
            capability: None,
            java: 21,
            activity: ".MainActivity",
            grants: &[],
            screens: Screens {
                simulators: &[
                    "iPhone 18 Pro",
                    "iPhone 17e",
                    "iPad Pro 13-inch (M5)",
                    "iPad Air 11-inch (M4)",
                    "iPad mini (A20 Pro)",
                    "iPhone Duo",
                ],
                emulators: &[("android-phone-full", 5590), ("android-tablet-full", 5592)],
                mac: true,
            },
            units: Units {
                ios: None,
                android: None,
            },
        }),
        // The deploys' Mac half (`dist`) and the release try on 5153, beside
        // the watch loop. The template's placeholder grep skips comments,
        // which `placeholders` can't, so it stays a line before `dist`.
        release: Some(Release {
            site_root: "target/site-release",
            split: true,
            budget: &[],
            binary: "app",
            deploys: &[
                ("staging", "secrets.staging.env"),
                ("production", "secrets.production.env"),
            ],
            placeholders: None,
            try_port: 5153,
            try_copies: false,
        }),
        native: None,
        // The scan's site on 5181, its Mailpit on 1121 and 8121, between
        // the lanes' ports.
        scan: Some(Scan {
            port: 5181,
            mail: SCAN_MAIL,
            raised: &["E2E_RATE_BURST", "E2E_AUTH_BURST"],
            path_field: "http.path",
            file_folders: &["pkg", "js", "vendor", "favicon", "uploads"],
            forms: &[
                "/login",
                "/register",
                "/forgot",
                "/reset",
                "/verify",
                "/verify/resend",
            ],
            languages: &[],
            // An empty post to the forgotten password's form mails nobody;
            // let through, it gets the form's own page.
            forged: &[Forged {
                path: "/forgot",
                passed: 200,
            }],
            // The scan's admin signed up afresh in each scan's database,
            // made an admin as the browser tests make theirs
            // (e2e/src/accounts.rs, `make_admin`); a password URL-safe,
            // within the site's 8 to 128 (src/models/users.rs).
            sign_in: Some(SignIn {
                page: "/account",
                email: "scan-admin@example.com",
                admin: Admin::SignedUp {
                    form: "/register",
                    name: "Scan Admin",
                    sql: "UPDATE users SET role = 'admin' WHERE email = '{email}'",
                    welcome: "Welcome to",
                    verify: "/verify",
                },
                password: (
                    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_",
                    32,
                ),
                login: ("/login", "/login/code"),
                code_mail: "sign-in code",
                cookie: "session",
            }),
            probes: false,
        }),
        site_command: &["cargo", "xtask", "scan-site"],
        // Gradle's own wrapper, generated; no shell kept here (the
        // maintainer's call, 2026-12-23).
        scripts: shared_ci::Scripts {
            allowed: &[
                "src-tauri/gen/android/gradlew",
                "src-tauri/gen/android/gradlew.bat",
            ],
            kept: false,
        },
    })
}
