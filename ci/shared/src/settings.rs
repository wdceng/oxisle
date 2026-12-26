//! A project's CI settings, written in its own `xtask/src/main.rs`.

/// Every setting is set, none has a default: one shared CI adds stops the
/// project's build until the project sets it. `None` and `&[]` mean none;
/// globs are `case` globs, `*` matching `/` too.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    /// The project's short name: the watcher's label and its log.
    pub name: &'static str,
    /// The Mac that keeps the results log, by its chip (`M5`); its ssh
    /// alias is the chip in lower case.
    pub log_mac: &'static str,
    /// The results log's path under that Mac's home folder
    /// (`E2E_RESULTS_LOG` on the command for another).
    pub log: &'static str,
    /// The Mac the runs run on, by its chip; any other refused.
    pub run_mac: &'static str,
    /// The browser lane `--lane` runs (the lane command's).
    pub lane: Option<&'static str>,
    /// The lane's command from the project's root (`&["cargo", "xtask",
    /// "lane"]`), the lane and its filters appended; `&[]` with no lane.
    pub lane_command: &'static [&'static str],
    /// The app's folder: its Rust tests run, its fmt and clippy checked,
    /// where it changed.
    pub app: Option<&'static str>,
    /// The files outside the app's folder its tests read, globs.
    pub app_sources: &'static [&'static str],
    /// The run Mac's checkout, under its home folder.
    pub run_repo: &'static str,
    /// The run checkout's origin where the merge pushes main (an ssh alias
    /// and a path); `None` where it is the project's own repo.
    pub run_origin: Option<&'static str>,
    /// The project repo's remote the merge merges on.
    pub remote: &'static str,
    /// The branch every task's branch merges into.
    pub main: &'static str,
    /// The folder the checks build in, apart from the runs'.
    pub check_target: &'static str,
    /// The browser half's wasm clippy features; `None` for no browser half.
    pub wasm_features: Option<&'static str>,
    /// The browser half's crates; `&[]` for the root's alone.
    pub wasm_packages: &'static [&'static str],
    /// The crates whose `wasm_bindgen_test`s each run runs in headless
    /// Chrome, the browser half's features on; `&[]` for none.
    pub wasm_tests: &'static [&'static str],
    /// The browser tests' crate's folder.
    pub e2e: Option<&'static str>,
    /// The paths whose change runs the JS and CSS lint, globs.
    pub lint_paths: &'static [&'static str],
    /// The scripts shellcheck leaves out, files only sourced.
    pub shellcheck_skip: &'static [&'static str],
    /// A browser change's paths, globs: green only with its lane run.
    pub browser_paths: &'static [&'static str],
    /// Whether a run waits while the run Mac is on battery.
    pub battery: Battery,
    /// What a commit may change and still carry an earlier run's verdict,
    /// globs; a changed test is never carried.
    pub carry_paths: &'static [&'static str],
    /// Whether the project has npm packages to install, lint and audit.
    pub npm: bool,
    /// The Cargo locks cargo audit reads, from the project's root.
    pub locks: &'static [&'static str],
    /// What `prepare` rewrites `.sqlx/` from; `None` where the project has
    /// no queries' cache.
    pub prepare: Option<Prepare>,
    /// The throwaway site the lanes and the scan start (`site-*`,
    /// `scan-site`); `None` where the project starts its own.
    pub site: Option<Site>,
    /// The release front end and the deploys' build (`wasm-size`, `dist`,
    /// `release-try`, `split-names`, `dev`, `probe sigterm`); `None` where
    /// there is none.
    pub release: Option<Release>,
    /// The browser lanes: their table, ports and devices (`lane-*`);
    /// `None` where the project has none.
    pub lanes: Option<Lanes>,
    /// The Tauri app in `app`'s folder, built for a run's site
    /// (`app-for`); `None` where the project has none.
    pub tauri: Option<Tauri>,
    /// The native apps beside the site (SwiftUI, Compose): their unit tests
    /// and lint where their paths changed; `None` where there are none.
    pub native: Option<Native>,
    /// What `scan` scans and checks; `None` where the project has no scan.
    pub scan: Option<Scan>,
    /// The command from the project's root that starts the scan's site and
    /// runs it until a TERM (`&["cargo", "xtask", "scan-site"]`); `&[]` with no scan.
    pub site_command: &'static [&'static str],
    /// The scripts `check` lets stay (every other script it refuses).
    pub scripts: Scripts,
}

/// The scripts `check` lets stay: every file tracked or new is refused that
/// is a script (`.sh`, `.bash`, `.zsh`, `.fish`, `.py`, `.rb`, `.pl`,
/// `.ps1`, `.bat`, `.cmd`, a `#!` first line, a `.swift` outside a Swift
/// package and an Xcode project's folder), unless listed here or kept.
#[derive(Debug, Clone, Copy)]
pub struct Scripts {
    /// The scripts allowed, globs from the root (Gradle's
    /// `&["android/gradlew", "android/gradlew.bat"]`).
    pub allowed: &'static [&'static str],
    /// Whether a line `# shell kept: <why>` keeps a script.
    pub kept: bool,
}

/// The native apps: a run takes their unit tests (`native-ios-unit`,
/// `native-android-unit`) and `check` their lint (`native-swift-lint`,
/// `native-kotlin-lint`) where a path of theirs changed.
#[derive(Debug, Clone, Copy)]
pub struct Native {
    /// The paths whose change runs their tests and lint, globs
    /// (`&["apple/*", "android/*"]`).
    pub paths: &'static [&'static str],
    /// The Xcode project from the root, its test scheme and the Simulator
    /// (`("apple/App.xcodeproj", "App", "iPhone 18 Pro")`); `None` for none.
    pub ios: Option<(&'static str, &'static str, &'static str)>,
    /// The Gradle project's folder from the root, its unit-test task and the
    /// Java major (`("android", "testDebugUnitTest", 21)`); `None` for none.
    pub android: Option<(&'static str, &'static str, u32)>,
    /// The Swift folders `swift format lint` reads; `&[]` for none.
    pub swift_lint: &'static [&'static str],
    /// The Kotlin folders ktlint reads; `&[]` for none.
    pub kotlin_lint: &'static [&'static str],
    /// The app lanes (`Lanes.apps`) that run the native apps in place of
    /// the Tauri app (`&["native-ios-27", "native-android-17"]`): the debug
    /// build of `ios`'s scheme for the Simulator, or `android`'s
    /// `assembleDebug`, installed and started over as an app lane's, driven
    /// by Appium; `&[]` for none.
    pub lanes: &'static [&'static str],
    /// The id both debug builds carry (E2E_APP).
    pub app_id: &'static str,
    /// The Android activity a native lane's start over starts
    /// (`"com.example.app.MainActivity"`).
    pub activity: &'static str,
    /// The native lanes' boot test, in place of the browser's
    /// (`"test(=native::the_app_opens)"`).
    pub boot_test: &'static str,
}

/// The Tauri app, built for a run's site: its start page's SITE, its CSP's
/// connect-src and its site capability's one address the run's.
#[derive(Debug, Clone, Copy)]
pub struct Tauri {
    /// The site's capability, its `remote.urls` the run's address alone
    /// (`Some("capabilities/site.json")`); `None` where the app has none.
    pub capability: Option<&'static str>,
    /// The Java major the Android build runs on where JAVA_HOME is unset
    /// (`21`).
    pub java: u32,
    /// The Android activity an app lane starts (`".MainActivity"`).
    pub activity: &'static str,
    /// The Android permissions granted after an app lane's fresh install
    /// (`&["android.permission.POST_NOTIFICATIONS"]`); `&[]` for none.
    pub grants: &'static [&'static str],
    /// The devices `screens` takes the app's pictures on.
    pub screens: Screens,
    /// The phones' own unit tests, run with the app's tests.
    pub units: Units,
}

/// The phones' own unit tests, Swift's on a Simulator and Kotlin's on the
/// JVM, which a run takes where it takes the app's tests (`ios-unit`,
/// `android-unit`).
#[derive(Debug, Clone, Copy)]
pub struct Units {
    /// The Xcode project from the app's folder, its test scheme and the
    /// Simulator (`("gen/apple/app.xcodeproj", "WaitingTests", "iPhone 18
    /// Pro")`); `None` for none.
    pub ios: Option<(&'static str, &'static str, &'static str)>,
    /// The Gradle unit-test task in `gen/android`
    /// (`testUniversalDebugUnitTest`); `None` for none.
    pub android: Option<&'static str>,
}

/// The app's pictures (`screens`): the devices, one at a time, then this
/// Mac's own app.
#[derive(Debug, Clone, Copy)]
pub struct Screens {
    /// The Simulators by name (`iPhone 18 Pro`), each on the newest
    /// runtime that has it; `&[]` for none.
    pub simulators: &'static [&'static str],
    /// The emulators: each AVD and the console port it boots on
    /// (`("android-phone-full", 5590)`), beside the lanes'; `&[]` for none.
    pub emulators: &'static [(&'static str, u16)],
    /// Whether this Mac's own app is shot at its two window sizes.
    pub mac: bool,
}

/// The throwaway site: built into `target/e2e` (`LOCO_ENV=e2e`), a fresh
/// database and Mailpit a run, served until a TERM.
#[derive(Debug, Clone, Copy)]
pub struct Site {
    /// The server's binary in `target/e2e/debug/` (`demo`).
    pub binary: &'static str,
    /// The database file a run starts without, in its folder, its `-wal`,
    /// `-shm` and `-journal` too (`demo_e2e.sqlite`).
    pub database: &'static str,
    /// The page that answers once the site is up (`/up`).
    pub health: &'static str,
    /// The build's commands, in order, from the project's root.
    pub build: &'static [&'static [&'static str]],
    /// The server binary's commands that fill the fresh database, in order
    /// (`&["db", "migrate"]`); `&[]` for none.
    pub seed: &'static [&'static [&'static str]],
}

/// The release front end, as a deploy builds it (`cargo leptos build
/// --release --frontend-only`, its files hashed): `wasm-size` reads it,
/// and `dist` builds it with the server binary for Linux.
#[derive(Debug, Clone, Copy)]
pub struct Release {
    /// The release site's folder, never the watch loop's (`target/site-release`).
    pub site_root: &'static str,
    /// Whether the front end is split (`--split`).
    pub split: bool,
    /// The most bytes, gzipped, a `pkg/` file of each kind may have, each
    /// file on its own (`("wasm", 90_000)`; `wasm`, `js` or `css`), refused
    /// over it by `wasm-size` and `dist`; `&[]` for no limit.
    pub budget: &'static [(&'static str, usize)],
    /// The server binary's name (`app`).
    pub binary: &'static str,
    /// Each deploy and its secrets file (`("production",
    /// "secrets.production.env")`); `production` alone runs the gates.
    pub deploys: &'static [(&'static str, &'static str)],
    /// What production asks about before it builds: a `grep -E` pattern and the
    /// paths it reads (`("UPISATI", &["src", "public"])`); `None` for none.
    pub placeholders: Option<(&'static str, &'static [&'static str])>,
    /// The release try's port, beside the watch loop's (`release-try`).
    pub try_port: u16,
    /// Whether the try starts on a copy of the development database (the
    /// settings' `prepare`), else on its own kept from try to try.
    pub try_copies: bool,
}

/// The browser lanes, each by its name and number: its ports the first of
/// each kind plus its number, and its device.
#[derive(Debug, Clone, Copy)]
pub struct Lanes {
    /// Each lane and its number (`("firefox", 2)`); a `-low` or `-beta`
    /// lane is its top-bar twin's kind.
    pub table: &'static [(&'static str, u16)],
    /// The first port of each kind.
    pub first_ports: LanePorts,
    /// The device each device lane starts.
    pub devices: &'static [(&'static str, Device)],
    /// The lanes that run alone: none beside them, and they beside none.
    pub alone: &'static [&'static str],
    /// Groups of lanes that run alone yet may run beside each other
    /// (`&[&["app-android-17", "app-ios-27"]]`), each its app built in turn
    /// (`lane-turn`); `&[]` for none.
    pub beside: &'static [&'static [&'static str]],
    /// The low bar's desktop browsers at their floors, each binary's major
    /// version (`("firefox-low", 128)`); its folder in E2E_LOW named for it.
    pub floors: &'static [(&'static str, u32)],
    /// The Simulators' iOS, the top bar's and the low bar's (`("27.3",
    /// "17.5")`); E2E_IOS and E2E_IOS_LOW name others.
    pub ios: (&'static str, &'static str),
    /// The low bar's Android Chrome, its image's own major (`124`), refused
    /// where the emulator's is another; E2E_ANDROID_LOW_CHROME names another.
    pub android_low_chrome: u32,
    /// The browser tests' manifest, from the root (`e2e/Cargo.toml`); each
    /// lane runs nextest's profile of its name.
    pub manifest: &'static str,
    /// The boot's one test, run alone first
    /// (`test(=boot::the_lane_opens_its_home_page)`).
    pub boot_test: &'static str,
    /// The lane's tests where it is given no arguments
    /// (`not test(/^boot::/)`).
    pub tests_filter: &'static str,
    /// The bars, each its families one after another, a family's lanes
    /// side by side, the devices first, longest first (`("high", &[MAIN,
    /// TABLETS])`).
    pub bars: &'static [(&'static str, &'static [&'static [&'static str]])],
    /// A bar's families on the big M1 (48 GB or more), in place of its own
    /// (`("high", &[ALL_AT_ONCE])`).
    pub big_mac: &'static [(&'static str, &'static [&'static [&'static str]])],
    /// The project's own files and folders in a lane's folder, cleared
    /// before each run of it (`&["admin-ready", "photos"]`).
    pub leftovers: &'static [&'static str],
    /// Each Mac's half of a bar in a full run, by `E2E_MAC`: the bar, the
    /// Mac (`m1`, `m5`) and its families (`("low", "m5", &[&["android-low"],
    /// &["android-tablet-low"]])`).
    pub halves: &'static [(
        &'static str,
        &'static str,
        &'static [&'static [&'static str]],
    )],
    /// The full run's rounds on each Mac: the Mac, then each round's bar and
    /// whether it takes the Mac's half (`("m5", &[("high", true)])`).
    pub full: &'static [(&'static str, &'static [(&'static str, bool)])],
    /// The Simulator lanes whose Safari is driven through Appium (XCUITest)
    /// in place of safaridriver, on the driver's port, its WebDriverAgent
    /// on the lane's `wda` port; `&[]` for none.
    pub appium: &'static [&'static str],
    /// The app lanes, each its system the number its name ends with
    /// (`app-ios-27`); each also in `devices`, an iOS one in `appium`;
    /// `&[]` for none.
    pub apps: &'static [AppLane],
}

/// An app lane: the Tauri app installed on its device and its own tests.
#[derive(Debug, Clone, Copy)]
pub struct AppLane {
    /// The lane's name in the table (`app-android-17`).
    pub lane: &'static str,
    /// The browser tests' module of its app tests (`app`, `app_ios`); read
    /// by the app lane's run in `lane`.
    pub module: &'static str,
    /// Its tests' filter in place of the module's (`Some("test(/smoke/)")`);
    /// `None` for the module's; read by the app lane's run in `lane`.
    pub tests: Option<&'static str>,
    /// The tests a release build runs, by name; `&[]` for none; read by the
    /// app lane's run in `lane`.
    pub release: &'static [&'static str],
}

/// A lane's ports, or the first of each kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LanePorts {
    /// The site.
    pub site: u16,
    /// Mailpit's SMTP.
    pub smtp: u16,
    /// Mailpit's web page.
    pub web: u16,
    /// The browser's driver.
    pub driver: u16,
    /// An Appium lane's WebDriverAgent.
    pub wda: u16,
}

/// The device a lane starts, by its name, or the one its variable names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    /// An iOS Simulator by its device's name (`iPhone 18 Pro`).
    Simulator {
        /// The device's name.
        name: &'static str,
        /// The variable that names another (`E2E_IPHONE`).
        variable: &'static str,
    },
    /// An Android emulator by its AVD and its console port.
    Emulator {
        /// The AVD's name (`android-phone`).
        avd: &'static str,
        /// The variable that names another (`E2E_AVD_PHONE`).
        variable: &'static str,
        /// Its console port (`5560`).
        port: u16,
    },
}

/// The site `scan` starts by the project's site command and scans,
/// and what it checks there besides the scanners' reports.
#[derive(Debug, Clone, Copy)]
pub struct Scan {
    /// The site's port, bound on 127.0.0.1; its health page the site's.
    pub port: u16,
    /// Mailpit's SMTP and web ports for `scan-site`.
    pub mail: (u16, u16),
    /// The rate limits' variables the site is started with, raised past
    /// what the attacks send (`E2E_RATE_BURST`): to 10,000,000, which a
    /// refill of up to half an hour fits.
    pub raised: &'static [&'static str],
    /// The site log's field that holds a request's path (`http.uri`).
    pub path_field: &'static str,
    /// The first folders of the paths left out of the routes listed, the
    /// files (`pkg`, `js`).
    pub file_folders: &'static [&'static str],
    /// The signed-out forms a scan must post to, by their route.
    pub forms: &'static [&'static str],
    /// The languages' first folders a form's route may sit under (`hr`
    /// for `/hr/contact`), each post counted for the form.
    pub languages: &'static [&'static str],
    /// Our own forged posts: three from another site refused (403), two
    /// from our own page let through to each target's own answer.
    pub forged: &'static [Forged],
    /// The admin ZAP is signed in as (`sign-in`); `None` where ZAP scans
    /// signed out alone.
    pub sign_in: Option<SignIn>,
    /// Whether `security/probes.sh` adds checks of the project's own.
    pub probes: bool,
}

/// The scan's admin, signed in as a person is: a fresh password, the
/// password at `login.0`, then the mailed code at `login.1`; its session
/// cookie the one ZAP puts on every request. The forms' fields are
/// `email`, `password`, `repeat`, `name`, `token` and `code`.
#[derive(Debug, Clone, Copy)]
pub struct SignIn {
    /// The page that answers 200 signed in (`/account`).
    pub page: &'static str,
    /// The admin's address, every mail read for it.
    pub email: &'static str,
    /// How the admin comes to be in the scan's database.
    pub admin: Admin,
    /// A fresh password's letters (none a word the site's rules refuse)
    /// and its length.
    pub password: (&'static str, usize),
    /// The form the email and the password go to (`/login`), then the one
    /// the mailed code goes to (`/login/code`).
    pub login: (&'static str, &'static str),
    /// What the code mail's subject holds; its code the first six digits
    /// in a row of its subject, else of its text.
    pub code_mail: &'static str,
    /// The session cookie's name (`session`).
    pub cookie: &'static str,
}

/// How the scan's admin comes to be.
#[derive(Debug, Clone, Copy)]
pub enum Admin {
    /// Seeded: its one-time link under `link` in the seed's `lane.env`,
    /// posted the fresh password as `password` and `repeat`.
    Seeded { link: &'static str },
    /// Signed up by the form at `form` (`name`, `email`, `password`), made
    /// an admin by `sql` in the scan's database (`{email}` the admin's,
    /// one row changed), its welcome mail (`welcome` in its subject)
    /// giving the token after `<verify>?token=`, posted to `verify`.
    SignedUp {
        form: &'static str,
        name: &'static str,
        sql: &'static str,
        welcome: &'static str,
        verify: &'static str,
    },
}

/// A forged post's target and the answer a post from our own page gets.
#[derive(Debug, Clone, Copy)]
pub struct Forged {
    /// The route posted to (`/contact`).
    pub path: &'static str,
    /// Its own answer to a post let through (`303`).
    pub passed: u16,
}

/// The development database `prepare` copies, and the migrations the copy
/// must hold, each from the project's root.
#[derive(Debug, Clone, Copy)]
pub struct Prepare {
    /// The development SQLite file (`app_development.sqlite`).
    pub database: &'static str,
    /// The migrations' folder, its files `m<digits>….rs` (`migration/src`).
    pub migrations: &'static str,
}

/// What a run does while the run Mac is on battery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Battery {
    /// It waits for power.
    Wait,
    /// It runs anyway.
    Run,
}
