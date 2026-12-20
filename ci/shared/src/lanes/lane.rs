//! One lane, start to end, in its own folder `target/e2e/<lane>/`: its name
//! held, its own site with a fresh database, Mailpit, its device and its
//! driver on the lane's ports; the boot test alone first, then the tests,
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

use crate::{Lanes, Settings, Site, nextest, running, site, steps};

use super::{
    devices::{self, Booted},
    drivers, summary,
    table::{self, Given, Named},
};

/// What the last run's tests left in the lane's folder.
const LEFT: [&str; 17] = [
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
];

/// What a lane started, stopped when it is dropped.
struct Lane<'a> {
    root: &'a Path,
    lanes: &'a Lanes,
    site: &'a Site,
    named: Named<'a>,
    ports: crate::LanePorts,
    dir: PathBuf,
    /// The variables every process the lane starts is given.
    env: Vec<(&'static str, String)>,
    driver: Vec<String>,
    device: Option<Given>,
    booted: Option<Booted>,
    serving: Option<Child>,
    driving: Option<Child>,
    /// The Mac's Safari the lane drives, quit at its end.
    safari: Option<&'static str>,
}

/// The lane `lane` run with nextest's `given` arguments: the project's own
/// command where it runs the lane, else shared CI's; its exit code.
pub fn run(root: &Path, settings: &Settings, lane: &str, given: &[String]) -> Result<u8, String> {
    let lanes = settings
        .lanes
        .ok_or("no lanes in this project's settings (lanes)")?;
    let named = table::named(&lanes, lane)?;
    if lanes.own_lanes.contains(&lane) {
        return own(root, &lanes, lane, given);
    }
    let site = settings
        .site
        .ok_or("no site in this project's settings (site)")?;
    steps::watch_signals().map_err(|error| format!("{error:#}"))?;
    let mut others = running::running(root, &running::held_here());
    others.retain(|other| other != lane);
    table::beside(&lanes, lane, &others)?;
    let _held = running::take(root, lane, std::process::id())?;
    let ran = held_run(root, &lanes, &site, named, given);
    // A lane that stopped before its boot says so where a bar and the
    // results log read it: its boot.txt and its summary's line.
    if let Err(said) = &ran
        && said != devices::STOPPED
        && !steps::stopped()
    {
        let said = format!("did not boot {lane}: {said}");
        let dir = root.join(site::TARGET).join(lane);
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join("boot.txt"), format!("{said}\n"));
        println!("== {lane}: did not run, {said}");
    }
    ran
}

/// The lane, its name held: everything from its driver's check on.
fn held_run(
    root: &Path,
    lanes: &Lanes,
    site: &Site,
    named: Named<'_>,
    given: &[String],
) -> Result<u8, String> {
    let lane = named.lane;
    let mut held = running::held_here();
    held.push(lane.to_owned());
    let ports = table::ports(lanes, &named);
    let driven = drivers::driven(lanes, &named, ports.driver)?;
    let safari = safari_app(lane);
    if let Some(app) = safari
        && quiet("pgrep", &["-xq", app])
    {
        return Err(format!(
            "{app} is open: quit it first (its windows hold up the test session)"
        ));
    }
    let dir = root.join(site::TARGET).join(lane);
    fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for name in LEFT {
        let _ = fs::remove_file(dir.join(name));
    }
    let _ = fs::remove_dir_all(dir.join("failures"));
    let mut taken = vec![ports.site, ports.smtp, ports.web];
    if !driven.driver.is_empty() {
        taken.push(ports.driver);
    }
    site::ports_free(&taken)?;
    let mut booting = Instant::now();
    if table::given("E2E_BUILT", "").is_empty() {
        site::build(root, site, &[lane.to_owned()])?;
        booting = Instant::now();
    }
    let lane_dir = format!("{}/{lane}", site::TARGET);
    let env = vec![
        ("E2E_HELD", held.join(" ")),
        ("E2E_PORT", ports.site.to_string()),
        ("E2E_SMTP_PORT", ports.smtp.to_string()),
        ("E2E_LANE_DIR", lane_dir),
        ("E2E_BINARY", driven.binary),
    ];
    site::seed(root, site, &dir, &env)?;
    let mut run = Lane {
        root,
        lanes,
        site,
        device: table::device(lanes, lane),
        named,
        ports,
        dir,
        env,
        driver: driven.driver,
        booted: None,
        serving: None,
        driving: None,
        safari,
    };
    run.serve()?;
    run.boot_device()?;
    run.drive(false);
    run.up()?;
    run.tests_env();
    if !run.boot(booting)? {
        return Ok(1);
    }
    run.tests(given)
}

/// The project's own command for its own lane, the lane and `given` after
/// it.
fn own(root: &Path, lanes: &Lanes, lane: &str, given: &[String]) -> Result<u8, String> {
    let mut command = steps::project_command(root, lanes.own_command)
        .ok_or("the project runs this lane, but no own command in its settings (own_command)")?;
    command.arg(lane).args(given);
    steps::run(&mut command, None)
        .map(|outcome| outcome.code())
        .map_err(|error| format!("{error:#}"))
}

/// The Mac's Safari a lane drives through safaridriver, if any.
fn safari_app(lane: &str) -> Option<&'static str> {
    match lane {
        "safari" => Some("Safari"),
        "safari-beta" => Some("Safari Technology Preview"),
        _ => None,
    }
}

/// A command run quietly to its end: whether it succeeded.
pub fn quiet(program: &str, args: &[&str]) -> bool {
    steps::command(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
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
                &format!("{}/{}", site::TARGET, self.named.lane),
                &self.ports.smtp.to_string(),
                &self.ports.web.to_string(),
            ])
            .process_group(0)
            .spawn()
            .map_err(|error| format!("site-serve: {error}"))?;
        self.serving = Some(child);
        Ok(())
    }

    /// The lane's device booted, an emulator's chromedriver its driver.
    fn boot_device(&mut self) -> Result<(), String> {
        let Some(device) = &self.device else {
            return Ok(());
        };
        let low = self.named.lane.ends_with("-low");
        let booted = devices::boot(self.lanes, device, &self.dir, self.ports.site, low)?;
        if !booted.driver.is_empty() {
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
        match self
            .command(program)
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

    /// The site and the driver, where the lane has one, up within a minute.
    fn up(&self) -> Result<(), String> {
        let driver = (!self.driver.is_empty()).then_some(self.ports.driver);
        site::up(&self.dir, self.site.health, self.ports.site, driver)
    }

    /// What the tests are given.
    fn tests_env(&mut self) {
        let localhost = |port: u16| format!("http://localhost:{port}");
        let device = self.booted.as_ref().map(|booted| booted.id.clone());
        let adb = format!("{}/platform-tools/adb", devices::android_sdk());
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
        ]);
    }

    /// nextest on the lane's profile, `args` after it.
    fn nextest(&self, args: &[String]) -> Command {
        let mut command = self.command("cargo");
        command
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
        args.extend(["-E".to_owned(), self.lanes.boot_test.to_owned()]);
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
        if let Some(mut driver) = self.driving.take() {
            let _ = steps::stop(&mut driver);
        }
        let until = Instant::now() + Duration::from_secs(10);
        while site::port_taken(self.ports.driver) && Instant::now() < until {
            thread::sleep(steps::TICK);
        }
        self.booted = None;
        self.boot_device()?;
        self.drive(true);
        self.up()
    }

    /// The boot first, alone: a session and the home page, or the lane
    /// stops here with why. A Simulator lane tries once, then once more
    /// with the Simulator and its driver afresh; every other lane takes
    /// nextest's own retry. Its word in boot.txt.
    fn boot(&mut self, booting: Instant) -> Result<bool, String> {
        let lane = self.named.lane;
        let simulator = matches!(self.device, Some(Given::Simulator(_)));
        let why_file = format!("target/e2e/{lane}/boot-why.txt");
        let booted = if !simulator {
            self.boot_test("boot-run.txt", &[])?.then(String::new)
        } else if self.boot_test("boot-run.txt", &["--retries", "0"])? {
            Some(String::new())
        } else {
            if let (Some(Given::Simulator(name)), Some(booted)) = (&self.device, &self.booted) {
                let why = devices::why(&self.dir, name, &booted.id);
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
                    .unwrap_or_else(|| format!("see target/e2e/{lane}/{last}"));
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
            println!("== {lane}: did not run, {said}");
        }
        Ok(booted.is_some())
    }

    /// The tests, shown and kept in nextest.txt as they run; then the
    /// tests skipped and why, the summary and the timings.
    fn tests(&self, given: &[String]) -> Result<u8, String> {
        let args = if given.is_empty() {
            vec!["-E".to_owned(), self.lanes.tests_filter.to_owned()]
        } else {
            given.to_vec()
        };
        let passed = self.tee(&args)?;
        // An emulator's crash buffer and macOS's reports of its process,
        // kept where they hold anything.
        if let (Some(Given::Emulator { .. }), Some(booted)) = (&self.device, &self.booted) {
            let mut crashed = devices::crash_log(&booted.id);
            if let Some(pid) = booted.emulator_pid() {
                for line in devices::emulator_crashes(&self.dir, pid) {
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
        print!("{}", summary::said(&self.dir, self.named.lane, &output));
        let timings = nextest::read(&self.path("timings.txt"));
        if !timings.is_empty() {
            println!();
            println!("Timings ({}/timings.txt):", self.dir.display());
            print!("{timings}");
        }
        Ok(u8::from(!passed))
    }

    /// nextest's run with `args`, its output both shown and in nextest.txt.
    fn tee(&self, args: &[String]) -> Result<bool, String> {
        tee(self.nextest(args), &self.path("nextest.txt")).map(|code| code == 0)
    }
}

/// A command run as a step, its output both shown and kept in `out`: its
/// exit code; `stopped` on a stop.
pub fn tee(mut command: Command, out: &Path) -> Result<u8, String> {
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
    let outcome = steps::run(&mut command, None);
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
        if let Some(mut driver) = self.driving.take() {
            let _ = steps::stop(&mut driver);
        }
        self.booted = None;
        if let Some(mut serving) = self.serving.take() {
            if let Some(pid) = i32::try_from(serving.id()).ok().and_then(Pid::from_raw) {
                let _ = kill_process(pid, Signal::CONT);
                let _ = kill_process(pid, Signal::TERM);
            }
            let _ = serving.wait();
        }
        if let Some(app) = self.safari {
            quiet("osascript", &["-e", &format!("quit app \"{app}\"")]);
            thread::sleep(Duration::from_secs(1));
            quiet("pkill", &["-x", app]);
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

    #[test]
    fn only_the_macs_safari_lanes_quit_safari() {
        assert_eq!(safari_app("safari"), Some("Safari"));
        assert_eq!(safari_app("safari-beta"), Some("Safari Technology Preview"));
        assert_eq!(safari_app("safari-ios"), None);
    }
}
