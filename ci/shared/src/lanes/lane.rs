//! One lane, start to end, in its own folder `target/e2e/<lane>/`: its name
//! held, its own site with a fresh database, Mailpit, its device and its
//! driver on the lane's ports; on an app lane the app built in its turn and
//! started over on the device; the boot test alone first, then the tests,
//! their summary; everything it started stopped however it ends.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read as _, Write as _},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process};

use crate::{AppLane, Lanes, Settings, Site, app_for, nextest, running, site, steps};

use super::{
    app, claim,
    devices::{self, Booted},
    drivers, summary,
    table::{self, Given, Named},
};

/// What the last run's tests left in the lane's folder.
const LEFT: [&str; 19] = [
    "boot.txt",
    "boot-run.txt",
    "boot-run-again.txt",
    "boot-why.txt",
    "nextest.txt",
    "timings.txt",
    "skipped.txt",
    "engine.txt",
    "not-up.log",
    "no-session",
    "no-session.txt",
    "session-failures",
    "session-failures.txt",
    "hung-sessions",
    "hung-sessions.txt",
    "not-run.txt",
    "crash.txt",
    "started.txt",
    "started.mark",
];

/// What a lane started, stopped when it is dropped.
struct Lane<'a> {
    root: &'a Path,
    lanes: &'a Lanes,
    site: &'a Site,
    named: Named<'a>,
    ports: crate::LanePorts,
    dir: &'a Path,
    /// The lane's folder under target/e2e: its name, an app's release
    /// build's `<lane>-release`.
    folder: String,
    /// The app lane's app; none on a browser lane.
    app: Option<AppRun<'a>>,
    /// The variables every process the lane starts is given.
    env: Vec<(&'static str, String)>,
    /// What the project's seed left for the tests (`serve` reads it for
    /// the server).
    seeded: Vec<(String, String)>,
    driver: Vec<String>,
    device: Option<Given>,
    booted: Option<Booted>,
    serving: Option<Child>,
    driving: Option<Child>,
    /// The Mac's Safari the lane drives, quit at its end.
    safari: Option<&'static str>,
}

/// The lane `lane` run with nextest's `given` arguments; its exit code.
pub fn run(
    root: &Path,
    settings: &Settings,
    (lanes, site): (&Lanes, &Site),
    lane: &str,
    given: &[String],
) -> Result<u8, String> {
    let named = table::named(lanes, lane)?;
    steps::watch_signals().map_err(|error| format!("{error:#}"))?;
    // Its name taken before the look beside it: of two lanes started
    // together, one that runs alone sees the other.
    let _held = running::take(root, lane, std::process::id())?;
    let mut held = running::held_here();
    held.push(lane.to_owned());
    table::beside(lanes, lane, &running::running(root, &held))?;
    running::still_at(root)?;
    let app = table::app(lanes, lane).map(|app| (app, app_for::release()));
    let ran = held_run(root, settings, lanes, site, named, app, given);
    let folder = folder(lane, app);
    // A lane that stopped before its boot says so where a bar and the
    // results log read it: its boot.txt and its summary's line.
    if let Err(said) = &ran
        && said != devices::STOPPED
        && !steps::stopped()
    {
        let said = format!("did not boot {lane}: {said}");
        let dir = root.join(site::TARGET).join(&folder);
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join("boot.txt"), format!("{said}\n"));
        println!("== {folder}: did not run, {said}");
    }
    ran
}

/// An app lane's app: its settings, its build's kind, its start, its build.
struct AppRun<'a> {
    lane: &'static AppLane,
    /// Whether the app is its release build (E2E_APP_RELEASE=1).
    release: bool,
    start: app::Start<'a>,
    /// The app built for the lane's site, copied into the lane's built/.
    built: Option<PathBuf>,
    /// The native apps' settings where the lane runs them, not the Tauri app.
    native: Option<crate::Native>,
}

/// The lane's folder under target/e2e: its name, or `<lane>-release` for
/// an app's release build (`app`: the app lane and whether a release).
fn folder(lane: &str, app: Option<(&AppLane, bool)>) -> String {
    match app {
        Some((_, true)) => format!("{lane}-release"),
        _ => lane.to_owned(),
    }
}

/// `folder` of the lane `lane` as this run's environment has it, for a bar.
pub(super) fn folder_of(lanes: &Lanes, lane: &str) -> String {
    folder(
        lane,
        table::app(lanes, lane).map(|app| (app, app_for::release())),
    )
}

/// Refused where the Mac's Safari `app` is open: its windows hold up the
/// test session, and the lane quits it at its end.
fn not_open(app: &str) -> Result<(), String> {
    if steps::quiet("pgrep", &["-xq", app]) {
        return Err(format!(
            "{app} is open: quit it first (its windows hold up the test session)"
        ));
    }
    Ok(())
}

/// The lane, its name held: everything from its driver's check on; `app`
/// an app lane's settings and whether its build is the release.
fn held_run(
    root: &Path,
    settings: &Settings,
    lanes: &Lanes,
    site: &Site,
    named: Named<'_>,
    app: Option<(&'static AppLane, bool)>,
    given: &[String],
) -> Result<u8, String> {
    let lane = named.lane;
    let mut held = running::held_here();
    held.push(lane.to_owned());
    let ports = table::ports(lanes, &named);
    let driven = drivers::driven(lanes, &named, ports.driver)?;
    // The Mac's one Safari claimed as a device is, across every repo.
    let safari = safari_app(lane);
    let _safari = match safari {
        Some(app) => {
            let claim = claim::wait_for_app(app, &claim::holder(root, lane))?;
            not_open(app)?;
            Some(claim)
        }
        None => None,
    };
    let folder = folder(lane, app);
    let dir = root.join(site::TARGET).join(&folder);
    // An app lane's start read first: a config with no id refuses the lane.
    let app_run = match app {
        Some((settings_of, release)) => Some(AppRun {
            lane: settings_of,
            release,
            start: app::start(root, settings, lanes, lane, &dir)?,
            built: None,
            native: app::native_of(settings, lane),
        }),
        None => None,
    };
    fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for name in LEFT {
        let _ = fs::remove_file(dir.join(name));
    }
    let _ = fs::remove_dir_all(dir.join("failures"));
    app::clear_why(&dir);
    for name in lanes.leftovers {
        let left = dir.join(name);
        let _ = fs::remove_file(&left).or_else(|_| fs::remove_dir_all(&left));
    }
    // An emulator's chromedriver, known once it has booted, takes the
    // driver's port too.
    let emulator = matches!(table::device(lanes, lane), Some(Given::Emulator { .. }));
    let mut taken = vec![ports.site, ports.smtp, ports.web];
    if !driven.driver.is_empty() || emulator {
        taken.push(ports.driver);
    }
    if lanes.appium.contains(&lane) {
        taken.push(ports.wda);
    }
    site::ports_free(&taken)?;
    site::build(root, site, &[lane.to_owned()])?;
    let booting = Instant::now();
    let lane_dir = format!("{}/{folder}", site::TARGET);
    let env = vec![
        ("E2E_HELD", held.join(" ")),
        ("E2E_PORT", ports.site.to_string()),
        ("E2E_SMTP_PORT", ports.smtp.to_string()),
        ("E2E_LANE_DIR", lane_dir),
        ("E2E_BINARY", driven.binary),
    ];
    let seeded = site::seed(root, site, &dir, &env)?;
    let mut run = Lane {
        root,
        lanes,
        site,
        device: table::device(lanes, lane),
        named,
        ports,
        dir: &dir,
        folder,
        app: app_run,
        env,
        seeded,
        driver: driven.driver,
        booted: None,
        serving: None,
        driving: None,
        safari: None,
    };
    run.serve()?;
    run.build_app()?;
    run.boot_device(None)?;
    run.start_over()?;
    // Looked at again: the build and the seed took minutes. Quit at the end
    // only once this lane drives it.
    if let Some(app) = safari {
        not_open(app)?;
        run.safari = safari;
    }
    run.drive(false);
    run.up()?;
    run.tests_env();
    if !run.boot(booting)? {
        return Ok(1);
    }
    run.tests(given)
}

/// The Mac's Safari a lane drives through safaridriver, if any.
fn safari_app(lane: &str) -> Option<&'static str> {
    match lane {
        "safari" => Some("Safari"),
        "safari-beta" => Some("Safari Technology Preview"),
        _ => None,
    }
}

/// nextest's flags that take a filter expression.
const FILTER_FLAGS: [&str; 3] = ["-E", "--filter-expr", "--filterset"];

/// An app lane's nextest arguments: its own tests (the settings' `tests`,
/// else its module's; a release build's list on its release) where it is
/// given no filter; each filter given (`-E x`, `-E=x`, `-Ex`,
/// `--filter-expr x`, `--filter-expr=x`, `--filterset x`, `--filterset=x`)
/// narrowed to its module, since a browser's test fails inside the app.
fn app_args(app: &AppLane, release: bool, given: &[String]) -> Vec<String> {
    let module = format!("test(/^{}::/)", app.module);
    let own = match (release, app.release, app.tests) {
        (true, names @ [_, ..], _) => format!("test(/^{}::({})$/)", app.module, names.join("|")),
        (_, _, Some(tests)) => tests.to_owned(),
        _ => module.clone(),
    };
    let narrowed = |expression: &str| format!("({expression}) and {module}");
    let mut args = Vec::new();
    let mut filtered = false;
    let mut rest = given.iter();
    while let Some(arg) = rest.next() {
        if FILTER_FLAGS.contains(&arg.as_str()) {
            if let Some(expression) = rest.next() {
                args.extend([arg.clone(), narrowed(expression)]);
                filtered = true;
                continue;
            }
        } else if let Some((flag, expression)) = arg.split_once('=')
            && FILTER_FLAGS.contains(&flag)
        {
            args.push(format!("{flag}={}", narrowed(expression)));
            filtered = true;
            continue;
        } else if let Some(expression) = arg.strip_prefix("-E")
            && !expression.is_empty()
        {
            args.push(format!("-E{}", narrowed(expression)));
            filtered = true;
            continue;
        }
        args.push(arg.clone());
    }
    if filtered {
        args
    } else {
        [vec!["-E".to_owned(), own], args].concat()
    }
}

/// What a failed boot's output says it panicked of: the line after its
/// first `panicked at`, trimmed, at most 200 characters.
fn panicked(output: &str) -> Option<String> {
    let mut lines = output.lines();
    lines.find(|line| line.contains("panicked at"))?;
    Some(lines.next()?.trim_start().chars().take(200).collect())
}

impl Lane<'_> {
    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// A command given the lane's variables, from the root.
    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = steps::command(program);
        command
            .envs(self.env.iter().map(|(name, value)| (*name, value.as_str())))
            .current_dir(self.root)
            .stdin(Stdio::null());
        command
    }

    /// Mailpit and the server under this binary's `site-serve`, in a group
    /// of their own.
    fn serve(&mut self) -> Result<(), String> {
        let this = std::env::current_exe().map_err(|error| format!("this binary: {error}"))?;
        let child = self
            .command(this)
            .args([
                "site-serve",
                &format!("{}/{}", site::TARGET, self.folder),
                &self.ports.smtp.to_string(),
                &self.ports.web.to_string(),
            ])
            .process_group(0)
            .spawn()
            .map_err(|error| format!("site-serve: {error}"))?;
        self.serving = Some(child);
        Ok(())
    }

    /// An app lane's app built for its site (`app-for`) in its turn (one
    /// app build at a time in the checkout), before its device boots, and
    /// copied into the lane's built/ before the turn is let go; or the
    /// refusal with app-for's last word.
    fn build_app(&mut self) -> Result<(), String> {
        let Some(app) = &self.app else {
            return Ok(());
        };
        if let (Some(native), Some(device)) = (app.native, &self.device) {
            let built = app::built_in_turn(self.root, &self.dir.join("built"), || {
                app::native_built(self.root, &native, device, self.dir)
            })?;
            if let Some(app) = &mut self.app {
                app.built = Some(built);
            }
            return Ok(());
        }
        let (platform, failed) = match &self.device {
            Some(Given::Simulator(_)) => ("ios", "the iPhone app's build failed"),
            Some(Given::Emulator { .. }) => ("android", "the app's build failed"),
            None => {
                return Err(format!(
                    "the app lane {} has no device (devices)",
                    self.named.lane
                ));
            }
        };
        let this = std::env::current_exe().map_err(|error| format!("this binary: {error}"))?;
        let address = format!("http://localhost:{}", self.ports.site);
        let built = app::built_in_turn(self.root, &self.dir.join("built"), || {
            let built = devices::run(
                self.dir,
                &this.to_string_lossy(),
                &["app-for", platform, &address],
                None,
            )?;
            eprint!("{}", built.err);
            let path = built.out.lines().last().unwrap_or_default().trim();
            if !built.ok || path.is_empty() {
                let last = devices::last_lines(built.err.trim_end(), 1);
                let last = last.strip_prefix("shared-ci app-for: ").unwrap_or(&last);
                return Err(format!("{failed}: {last}"));
            }
            Ok(PathBuf::from(path))
        })?;
        if let Some(app) = &mut self.app {
            app.built = Some(built);
        }
        Ok(())
    }

    /// An app lane's app started over on its booted device: over its kept
    /// build, then fresh.
    fn start_over(&self) -> Result<(), String> {
        let (Some(app), Some(device), Some(booted)) = (&self.app, &self.device, &self.booted)
        else {
            return Ok(());
        };
        let Some(built) = &app.built else {
            return Ok(());
        };
        app::start_over(&app.start, device, booted, built)
    }

    /// The lane's device booted, an emulator's chromedriver its driver;
    /// `claim` its claim where the lane holds it already.
    fn boot_device(&mut self, claim: Option<claim::Claim>) -> Result<(), String> {
        let Some(device) = &self.device else {
            return Ok(());
        };
        let used = devices::use_of(self.lanes, self.named.lane)?;
        let claim = match claim {
            Some(claim) => claim,
            None => claim::wait(device, &claim::holder(self.root, self.named.lane))?,
        };
        let booted = devices::boot(self.lanes, device, self.dir, self.ports.site, used, claim)?;
        // Under Appium, an emulator's chromedriver is not the lane's driver.
        if !booted.driver.is_empty() && !self.appium() {
            self.driver = vec![
                booted.driver.clone(),
                format!("--port={}", self.ports.driver),
            ];
        }
        self.booted = Some(booted);
        Ok(())
    }

    /// The driver, its log in driver.log (`again`: added to it).
    fn drive(&mut self, again: bool) {
        let Some((program, args)) = self.driver.split_first() else {
            return;
        };
        let Ok(mut log) = OpenOptions::new()
            .create(true)
            .write(true)
            .append(again)
            .truncate(!again)
            .open(self.path("driver.log"))
        else {
            return;
        };
        let out = log.try_clone().map_or(Stdio::null(), Stdio::from);
        let err = log.try_clone().map_or(Stdio::null(), Stdio::from);
        let mut driver = self.command(program);
        // Appium's UiAutomator2 finds the SDK by this alone.
        if matches!(self.device, Some(Given::Emulator { .. })) {
            driver.env("ANDROID_HOME", devices::android_sdk());
        }
        match driver
            .args(args)
            .stdout(out)
            .stderr(err)
            .process_group(0)
            .spawn()
        {
            Ok(child) => self.driving = Some(child),
            Err(error) => {
                let _ = writeln!(log, "{program}: {error}");
            }
        }
    }

    /// Whether Appium drives the lane's Safari.
    fn appium(&self) -> bool {
        self.lanes.appium.contains(&self.named.lane)
    }

    /// The driver stopped; under Appium, its WebDriverAgent too, whose
    /// xcodebuild would outlive it and boot the Simulator again.
    fn stop_driver(&mut self) {
        if let Some(mut driver) = self.driving.take() {
            let _ = steps::stop(&mut driver);
        }
        if self.appium()
            && let Some(booted) = &self.booted
        {
            drivers::stop_wda(&booted.id);
        }
    }

    /// The site and the driver, where the lane has one, up within a minute.
    fn up(&self) -> Result<(), String> {
        let driver = (!self.driver.is_empty()).then_some(self.ports.driver);
        site::up(self.dir, self.site.health, self.ports.site, driver)
    }

    /// What the tests are given.
    fn tests_env(&mut self) {
        let localhost = |port: u16| format!("http://localhost:{port}");
        let device = self.booted.as_ref().map(|booted| booted.id.clone());
        let adb = devices::adb();
        let wda = if self.appium() {
            self.ports.wda.to_string()
        } else {
            String::new()
        };
        let bin = self
            .root
            .join(site::TARGET)
            .join("debug")
            .join(self.site.binary);
        self.env.extend([
            ("E2E_BROWSER", self.named.lane.to_owned()),
            ("E2E_BASE", localhost(self.ports.site)),
            ("E2E_DRIVER", localhost(self.ports.driver)),
            ("E2E_MAILPIT", localhost(self.ports.web)),
            ("E2E_DIR", self.dir.display().to_string()),
            ("E2E_DEVICE", device.unwrap_or_default()),
            ("E2E_ADB", adb),
            ("E2E_BIN", bin.display().to_string()),
            ("E2E_ROOT", self.root.display().to_string()),
            ("E2E_WDA_PORT", wda),
            (
                "E2E_APP",
                self.app
                    .as_ref()
                    .map(|app| app.start.app_id().to_owned())
                    .unwrap_or_default(),
            ),
        ]);
    }

    /// nextest on the lane's profile, `args` after it.
    fn nextest(&self, args: &[String]) -> Command {
        let mut command = site::dressed(self.command("cargo"));
        command
            .envs(self.seeded.iter().map(|(name, value)| (name, value)))
            .args(["nextest", "run", "--manifest-path", self.lanes.manifest])
            .args(["--profile", self.named.lane])
            .args(args);
        command
    }

    /// The boot test alone, its output into `out`, `flags` before its filter.
    fn boot_test(&self, out: &str, flags: &[&str]) -> Result<bool, String> {
        let path = self.path(out);
        let file = File::create(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let err = file.try_clone().map_err(|error| error.to_string())?;
        let mut args: Vec<String> = flags.iter().map(|flag| (*flag).to_owned()).collect();
        // A native lane boots by its apps' own test: the browser's would open
        // a web page inside the app.
        let boot = self
            .app
            .as_ref()
            .and_then(|app| app.native)
            .map_or(self.lanes.boot_test, |native| native.boot_test);
        args.extend(["-E".to_owned(), boot.to_owned()]);
        let mut command = self.nextest(&args);
        command.stdout(file).stderr(err);
        match steps::run(&mut command, None).map_err(|error| format!("{error:#}"))? {
            steps::Outcome::Exited(status) => Ok(status.success()),
            steps::Outcome::Stopped => Err(devices::STOPPED.to_owned()),
            steps::Outcome::OutOfTime => Ok(false),
        }
    }

    /// The Simulator and its driver started afresh: a driver that answered
    /// its status and then never the first session's request did the same
    /// on nextest's own retry, which reuses both.
    fn restart_simulator(&mut self) -> Result<(), String> {
        self.stop_driver();
        let until = Instant::now() + Duration::from_secs(10);
        while site::port_taken(self.ports.driver) && Instant::now() < until {
            thread::sleep(steps::TICK);
        }
        // Its claim kept: another run waiting for the device never gets it
        // between the two boots.
        let claim = self.booted.as_mut().and_then(devices::Booted::claim_kept);
        self.booted = None;
        self.boot_device(claim)?;
        self.drive(true);
        self.up()
    }

    /// The boot first, alone: a session and the home page, or the lane
    /// stops here with why. A browser's Simulator lane tries once, then
    /// once more with the Simulator and its driver afresh; every other lane
    /// (an app lane, whose app a restart would lose) takes nextest's own
    /// retry. Its word in boot.txt.
    fn boot(&mut self, booting: Instant) -> Result<bool, String> {
        let lane = self.named.lane;
        let folder = self.folder.clone();
        let simulator = self.app.is_none() && matches!(self.device, Some(Given::Simulator(_)));
        let why_file = format!("target/e2e/{folder}/boot-why.txt");
        let booted = if !simulator {
            self.boot_test("boot-run.txt", &[])?.then(String::new)
        } else if self.boot_test("boot-run.txt", &["--retries", "0"])? {
            Some(String::new())
        } else {
            if let (Some(Given::Simulator(name)), Some(booted)) = (&self.device, &self.booted) {
                let why = devices::why(self.dir, name, &booted.id);
                let _ = fs::write(self.path("boot-why.txt"), why);
            }
            eprintln!(
                "the {lane} lane's first session failed: the Simulator and its driver started afresh, the boot tried again ({why_file})"
            );
            self.restart_simulator()?;
            self.boot_test("boot-run-again.txt", &[])?
                .then(|| format!(", after a restart ({why_file})"))
        };
        let seconds = booting.elapsed().as_secs();
        let said = match &booted {
            Some(after) => format!("booted {lane} in {seconds} s{after}"),
            None => {
                let last = if fs::metadata(self.path("boot-run-again.txt"))
                    .is_ok_and(|meta| meta.len() > 0)
                {
                    "boot-run-again.txt"
                } else {
                    "boot-run.txt"
                };
                let why = panicked(&nextest::read(&self.path(last)))
                    .unwrap_or_else(|| format!("see target/e2e/{folder}/{last}"));
                let more = if self.path("boot-why.txt").is_file() {
                    format!(" ({why_file})")
                } else {
                    String::new()
                };
                format!("did not boot {lane}: {why}{more}")
            }
        };
        let _ = fs::write(self.path("boot.txt"), format!("{said}\n"));
        if booted.is_some() {
            println!("{said}");
        } else {
            eprintln!("{said}");
            println!("== {folder}: did not run, {said}");
        }
        Ok(booted.is_some())
    }

    /// The tests, shown and kept in nextest.txt as they run; then the
    /// tests skipped and why, the summary, an app's starts and its kept
    /// build, and the timings.
    fn tests(&self, given: &[String]) -> Result<u8, String> {
        let args = match &self.app {
            Some(app) => app_args(app.lane, app.release, given),
            None if given.is_empty() => vec!["-E".to_owned(), self.lanes.tests_filter.to_owned()],
            None => given.to_vec(),
        };
        let passed = self.tee(&args)?;
        // An emulator's crash buffer and macOS's reports of its process,
        // kept where they hold anything.
        if let (Some(Given::Emulator { .. }), Some(booted)) = (&self.device, &self.booted) {
            let mut crashed = devices::crash_log(&booted.id);
            if let Some(pid) = booted.emulator_pid() {
                for line in devices::emulator_crashes(self.dir, pid) {
                    crashed.push_str(&line);
                    crashed.push('\n');
                }
            }
            if !crashed.trim().is_empty() {
                let _ = fs::write(self.path("crash.txt"), crashed);
            }
        }
        let skipped: std::collections::BTreeSet<String> = nextest::read(&self.path("skipped.txt"))
            .lines()
            .map(str::to_owned)
            .collect();
        if !skipped.is_empty() {
            println!();
            println!(
                "Skipped, {} ({}/skipped.txt):",
                skipped.len(),
                self.dir.display()
            );
            for line in &skipped {
                println!("{line}");
            }
        }
        println!();
        let output = nextest::read(&self.path("nextest.txt"));
        print!("{}", summary::said(self.dir, &self.folder, &output));
        // Red too where every test skipped itself, as its line is judged.
        let ran = nextest::counts(&output).map_or(0, |counts| counts.passed + counts.flaky);
        let mut failed = !passed || usize::try_from(ran).unwrap_or(0) <= skipped.len();
        if let Some(app) = &self.app
            && let Some(built) = &app.built
        {
            failed |= app::judge_starts(&app.start);
            // Green with all its tests run, its build kept for the next
            // run's start over it; a run given anything (a filter, a name,
            // a flag), a release build and a lane's own few tests keep nothing.
            if !failed && given.is_empty() && !app.release && app.lane.tests.is_none() {
                app::keep(&app.start, built);
            }
        }
        let timings = nextest::read(&self.path("timings.txt"));
        if !timings.is_empty() {
            println!();
            println!("Timings ({}/timings.txt):", self.dir.display());
            print!("{timings}");
        }
        Ok(u8::from(failed))
    }

    /// nextest's run with `args`, its output both shown and in nextest.txt.
    fn tee(&self, args: &[String]) -> Result<bool, String> {
        tee(self.nextest(args), &self.path("nextest.txt"), steps::run).map(|code| code == 0)
    }
}

/// A command run as a step by `run` (`steps::run`, or `steps::run_lane` for
/// a bar), its output both shown and kept in `out`: its exit code;
/// `stopped` on a stop.
pub fn tee(mut command: Command, out: &Path, run: steps::Runner) -> Result<u8, String> {
    let mut kept = File::create(out).map_err(|error| format!("{}: {error}", out.display()))?;
    let (mut reader, writer) = std::io::pipe().map_err(|error| format!("a pipe: {error}"))?;
    let err = writer.try_clone().map_err(|error| error.to_string())?;
    command.stdout(writer).stderr(err);
    let copying = thread::spawn(move || {
        let mut buffer = [0_u8; 8192];
        let mut shown = std::io::stdout();
        while let Ok(read) = reader.read(&mut buffer) {
            if read == 0 {
                break;
            }
            let _ = shown.write_all(&buffer[..read]);
            let _ = shown.flush();
            let _ = kept.write_all(&buffer[..read]);
        }
    });
    let outcome = run(&mut command, None);
    // The pipe's writing ends the command's alone: dropped, the copy ends
    // with the step.
    drop(command);
    let _ = copying.join();
    match outcome.map_err(|error| format!("{error:#}"))? {
        steps::Outcome::Stopped => Err(devices::STOPPED.to_owned()),
        outcome => Ok(outcome.code()),
    }
}

impl Drop for Lane<'_> {
    /// Everything the lane started stopped and waited for: its driver, its
    /// device, its site (resumed first: a test may have left it paused),
    /// its Safari.
    fn drop(&mut self) {
        self.stop_driver();
        self.booted = None;
        if let Some(mut serving) = self.serving.take() {
            if let Some(pid) = i32::try_from(serving.id()).ok().and_then(Pid::from_raw) {
                let _ = kill_process(pid, Signal::CONT);
            }
            let _ = steps::stop(&mut serving);
        }
        if let Some(app) = self.safari {
            steps::quiet("osascript", &["-e", &format!("quit app \"{app}\"")]);
            thread::sleep(Duration::from_secs(1));
            steps::quiet("pkill", &["-x", app]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_boot_says_the_line_after_its_panic() {
        let output =
            "x\nthread 'boot' panicked at e2e/tests/boot.rs:9:5:\n   no session: refused\nmore\n";
        assert_eq!(panicked(output), Some("no session: refused".to_owned()));
        assert_eq!(panicked("nothing\n"), None);
    }

    fn words(args: &[&str]) -> Vec<String> {
        args.iter().map(|&arg| arg.to_owned()).collect()
    }

    const ANDROID: AppLane = AppLane {
        lane: "app-android-17",
        module: "app",
        tests: None,
        release: &["a_start", "the_site"],
    };

    /// Its own tests, given no filter (flags alone are none).
    fn own(args: &[&str]) -> Vec<String> {
        words(args)
    }

    #[test]
    fn an_app_lane_with_no_filter_runs_its_own_tests() {
        assert_eq!(
            app_args(&ANDROID, false, &[]),
            own(&["-E", "test(/^app::/)"])
        );
        assert_eq!(
            app_args(&ANDROID, true, &[]),
            own(&["-E", "test(/^app::(a_start|the_site)$/)"])
        );
        assert_eq!(
            app_args(&ANDROID, true, &words(&["--retries", "0"])),
            own(&["-E", "test(/^app::(a_start|the_site)$/)", "--retries", "0"])
        );
        let smoke = AppLane {
            tests: Some("test(/^app_ios::(a_start)$/)"),
            module: "app_ios",
            ..ANDROID
        };
        assert_eq!(
            app_args(&smoke, false, &words(&["--no-capture"])),
            own(&["-E", "test(/^app_ios::(a_start)$/)", "--no-capture"])
        );
        assert_eq!(
            app_args(&smoke, true, &[]),
            own(&["-E", "test(/^app_ios::(a_start|the_site)$/)"])
        );
        let unlisted = AppLane {
            release: &[],
            ..ANDROID
        };
        assert_eq!(
            app_args(&unlisted, true, &[]),
            own(&["-E", "test(/^app::/)"])
        );
    }

    #[test]
    fn an_app_lanes_filter_is_narrowed_to_its_module_in_each_form() {
        let narrowed = "(test(x)) and test(/^app::/)";
        for (given, said) in [
            (words(&["-E", "test(x)"]), words(&["-E", narrowed])),
            (
                words(&["--filterset", "test(x)"]),
                words(&["--filterset", narrowed]),
            ),
            (
                words(&["--filter-expr", "test(x)"]),
                words(&["--filter-expr", narrowed]),
            ),
            (words(&["-E=test(x)"]), vec![format!("-E={narrowed}")]),
            (words(&["-Etest(x)"]), vec![format!("-E{narrowed}")]),
            (
                words(&["--filter-expr=test(x)"]),
                vec![format!("--filter-expr={narrowed}")],
            ),
            (
                words(&["--retries", "0", "--filterset=test(x)"]),
                vec![
                    "--retries".to_owned(),
                    "0".to_owned(),
                    format!("--filterset={narrowed}"),
                ],
            ),
        ] {
            assert_eq!(app_args(&ANDROID, true, &given), said, "{given:?}");
        }
        assert_eq!(
            app_args(&ANDROID, false, &words(&["-E"])),
            own(&["-E", "test(/^app::/)", "-E"])
        );
    }

    #[test]
    fn only_the_macs_safari_lanes_quit_safari() {
        assert_eq!(safari_app("safari"), Some("Safari"));
        assert_eq!(safari_app("safari-beta"), Some("Safari Technology Preview"));
        assert_eq!(safari_app("safari-ios"), None);
    }
}
