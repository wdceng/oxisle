//! `run <hash> <branch> [flags]`: a commit's runs, by its hash, in the
//! checkout of its own, by the xtask the hash pins (the hop):
//!
//! - `--app`, `--no-app`: the app's Rust tests run, or not; else they run
//!   where the app's folder (or a file its tests read) differs from main
//!   since the branch left it. The native apps' unit tests follow the same
//!   flags, else run where a path of theirs changed.
//! - `--on <host>`: the same run started in that Mac's run checkout, apart
//!   from the terminal, its output in `/tmp/<name>-run-<hash>.txt` there.
//! - `--lane none|all|<filter>`: the project's browser lane (its `lane_command`);
//!   by default the hash's lane note's filter where the branch changed a
//!   browser path (red where it has none), else none.
//! - `--carried-from <hash> <why>`: no tests run, the suite's line carried
//!   from an earlier hash a run of its own marked green, its ancestor, with
//!   nothing changed since outside the carry paths and no test changed.
//!
//! One run a checkout at a time, the next waiting on the lock. The hash and
//! main fetched, the hash checked out, its npm packages installed, then the
//! suite, the lint, the app's tests, the advisories and the lane, each run
//! whatever the one before found, its output kept in `target/ci/<hash>/`,
//! its line in the results log; the verdict marked on the hash last. A
//! start that fails is one red `run` line, no mark, nothing after it. Exits
//! 1 where a line is red, a carry is refused or the mark is not made, 2 on
//! a wrong call, 130 stopped (the step stopped first, the hash unmarked).

use std::{
    env,
    ffi::OsString,
    fmt,
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result};

use crate::{
    Settings, advisories, carry,
    git::{self, git},
    glob,
    hop::{self, Hop},
    lanes,
    lock::{self, Lock},
    log::{self, Verdict},
    nextest::{self, read},
    notes::{self, LANE_NOT_RUN, field, filter_of},
    steps::{self, Outcome},
    units, wasm,
};

const USAGE: &str = "usage: cargo xtask run <hash> <branch> [--on <host>] [--app|--no-app] [--lane none|all|<filter>] [--carried-from <hash> <why>], from its checkout";

/// The run ended with this exit code, its words already said.
#[derive(Debug)]
struct Halt(u8);

impl fmt::Display for Halt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the run ended, exit {}", self.0)
    }
}

impl std::error::Error for Halt {}

/// Ended with `code`, after `words` on stderr.
fn halt(code: u8, words: &str) -> anyhow::Error {
    eprintln!("shared-ci run: {words}");
    Halt(code).into()
}

/// Which of the browser lane's tests a run runs.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Lane {
    None,
    All,
    Filter(String),
}

impl Lane {
    fn of(word: &str) -> Self {
        match word {
            "none" => Self::None,
            "all" => Self::All,
            filter => Self::Filter(filter.to_owned()),
        }
    }
}

/// A run's words.
struct Flags {
    hash: String,
    branch: String,
    app: Option<bool>,
    lane: Lane,
    carry: Option<(String, String)>,
    /// `--on <host>`: started on that Mac instead, apart from the terminal.
    on: Option<String>,
}

/// The words after `run`; `None` where they are wrong.
fn flags(rest: &[OsString]) -> Option<Flags> {
    let words: Vec<&str> = rest
        .iter()
        .map(|word| word.to_str())
        .collect::<Option<_>>()?;
    let (hash, branch, mut rest) = match words.as_slice() {
        [hash, branch, rest @ ..] if !hash.is_empty() && !branch.is_empty() => {
            (*hash, *branch, rest)
        }
        _ => return None,
    };
    let mut flags = Flags {
        hash: hash.to_owned(),
        branch: branch.to_owned(),
        app: None,
        lane: Lane::None,
        carry: None,
        on: None,
    };
    while let Some((word, after)) = rest.split_first() {
        rest = after;
        match *word {
            "--on" if flags.on.is_none() => {
                let (host, after) = rest.split_first()?;
                if !steps::plain(host, ".-_@") {
                    return None;
                }
                flags.on = Some((*host).to_owned());
                rest = after;
            }
            "--app" => flags.app = Some(true),
            "--no-app" => flags.app = Some(false),
            "--lane" => {
                let (lane, after) = rest.split_first().filter(|(lane, _)| !lane.is_empty())?;
                flags.lane = Lane::of(lane);
                rest = after;
            }
            // The reason is every word after the hash, as a shell over ssh splits it.
            "--carried-from" => {
                let (from, why) = rest.split_first()?;
                if from.is_empty() || why.is_empty() {
                    return None;
                }
                flags.carry = Some(((*from).to_owned(), why.join(" ")));
                rest = &[];
            }
            _ => return None,
        }
    }
    Some(flags)
}

/// The word `run`: hopped to the hash's own xtask, then its runs.
pub fn run(settings: &Settings, args: &[OsString]) -> Result<u8> {
    let Some(flags) = args.get(1..).and_then(flags) else {
        eprintln!("{USAGE}");
        return Ok(2);
    };
    if let Some(host) = &flags.on {
        return Ok(started_on(settings, host, &flags, args));
    }
    let root = git::root().map_err(|error| halt(2, &format!("{error:#}")));
    let outcome = root.and_then(|root| {
        let root = in_run_repo(settings, root);
        fetched_for_hop(&root, &flags);
        match hop::to(&root, args)? {
            Hop::Stopped => Err(halt(130, "stopped before the run")),
            Hop::Here => Run::start(settings, root, flags),
        }
    });
    match outcome {
        Ok(code) => Ok(code),
        Err(error) => match error.downcast_ref::<Halt>() {
            Some(Halt(code)) => Ok(*code),
            None => Err(error),
        },
    }
}

/// The run started on the Mac `host` in its run checkout, the same words
/// but `--on`, apart from the terminal; its output in
/// `/tmp/<name>-run-<hash>.txt` there. 0 started, 1 not.
fn started_on(settings: &Settings, host: &str, flags: &Flags, args: &[OsString]) -> u8 {
    // The one `--on` the flags read: before `--carried-from`, whose reason
    // keeps every word after it.
    let mut words = Vec::new();
    let mut dropping = true;
    let mut rest = args.iter().map(|arg| arg.to_string_lossy());
    while let Some(word) = rest.next() {
        if dropping && word == "--on" {
            rest.next();
            dropping = false;
        } else {
            dropping &= word != "--carried-from";
            words.push(log::quoted(&word));
        }
    }
    let file: String = flags
        .hash
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let out = format!("/tmp/{}-run-{file}.txt", settings.name);
    let command = log::quoted(&format!("cargo xtask {}", words.join(" ")));
    let remote = format!(
        "cd {} && (nohup zsh -lc {command} > {out} 2>&1 < /dev/null &)",
        log::quoted(settings.run_repo)
    );
    match steps::on_host(host, &remote) {
        Ok(()) => {
            println!(
                "shared-ci run: {} started on {host}, its output {host}:{out}",
                flags.hash
            );
            0
        }
        Err(error) => {
            eprintln!("shared-ci run: {error}");
            1
        }
    }
}

/// The run repo where `run` was started on the run Mac in another checkout
/// (the project's own folder), so the run never touches that folder; once
/// hopped, on another Mac, or with no run repo, `root` itself.
fn in_run_repo(settings: &Settings, root: PathBuf) -> PathBuf {
    if env::var_os(hop::MARK).is_some() {
        return root;
    }
    let Ok(notes::Runs::Here(repo)) = notes::runs(settings) else {
        return root;
    };
    match (repo.canonicalize(), root.canonicalize()) {
        (Ok(there), Ok(here)) if there != here && there.join(".git").exists() => {
            println!("shared-ci run: in {} (the run repo)", there.display());
            there
        }
        _ => root,
    }
}

/// The branch fetched where the hash is not in the checkout yet, so the
/// hop finds its xtask; once hopped, or where the fetch fails, nothing
/// more (the hop names a hash still missing).
fn fetched_for_hop(root: &Path, flags: &Flags) {
    if std::env::var_os(hop::MARK).is_some() {
        return;
    }
    if git::full_hash(root, &flags.hash).is_ok() {
        return;
    }
    if let Err(error) = git(root, &["fetch", "-q", "origin", &flags.branch]) {
        eprintln!("shared-ci run: {} not fetched: {error:#}", flags.branch);
    }
}

/// A run under way.
struct Run<'a> {
    settings: &'a Settings,
    root: PathBuf,
    full: String,
    hash: String,
    branch: String,
    mac: &'static str,
    said: Vec<String>,
    red: bool,
    out_dir: PathBuf,
}

impl<'a> Run<'a> {
    fn start(settings: &'a Settings, root: PathBuf, flags: Flags) -> Result<u8> {
        if flags.app == Some(true) && settings.app.is_none() {
            return Err(halt(2, "--app, but no app in the project's settings (app)"));
        }
        if flags.lane != Lane::None && settings.lane.is_none() {
            return Err(halt(
                2,
                "--lane, but no lane in the project's settings (lane)",
            ));
        }
        if flags.lane != Lane::None && settings.lane_command.is_empty() {
            return Err(halt(
                2,
                "--lane, but no lane command in the project's settings (lane_command)",
            ));
        }
        let full =
            git::full_hash(&root, &flags.hash).map_err(|error| halt(2, &format!("{error:#}")))?;
        let hash = git::short(&root, &full)?;
        let out_dir = lock::ci_dir(&root).join(&hash);
        let mut run = Run {
            settings,
            root,
            full,
            hash,
            branch: flags.branch.clone(),
            mac: log::mac_of(),
            said: Vec::new(),
            red: false,
            out_dir,
        };
        run.go(&flags)
    }

    /// A run's line, printed, logged and kept for the mark.
    fn line(&mut self, run: &str, verdict: Verdict, words: &str) -> Result<()> {
        let text = log::line(
            self.settings,
            &self.hash,
            &self.branch,
            run,
            self.mac,
            verdict.as_str(),
            words,
        )?;
        self.said.push(text);
        self.red |= verdict == Verdict::Red;
        Ok(())
    }

    /// A start that failed: its red `run` line, and nothing after it.
    fn refuse(&mut self, why: &str) -> anyhow::Error {
        if let Err(error) = self.line("run", Verdict::Red, &format!("did not run: {why}")) {
            eprintln!("shared-ci run: {error:#}");
        }
        Halt(1).into()
    }

    /// Stopped by a TERM, an INT or a HUP: the hash unmarked.
    fn stopped(&self) -> anyhow::Error {
        halt(130, &format!("stopped, {} left unmarked", self.hash))
    }

    /// A command as the run's steps start it: in the checkout, its builds in
    /// the checkout's own target/, the run's hash, branch and Mac and this
    /// binary given to the project's scripts.
    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = steps::command(program);
        command.current_dir(&self.root);
        self.dressed(command)
    }

    /// A step's command given the run's own environment.
    fn dressed(&self, mut command: Command) -> Command {
        command
            .env_remove("CARGO_TARGET_DIR")
            .env("CI_HASH", &self.hash)
            .env("CI_BRANCH", &self.branch)
            .env("CI_WHERE", self.mac);
        if let Ok(binary) = env::current_exe() {
            command.env("CI_BIN", binary);
        }
        command
    }

    /// A run's output file in `target/ci/<hash>/`.
    fn kept(&self, name: &str) -> PathBuf {
        self.out_dir.join(format!("{name}.txt"))
    }

    /// A step, its output in `out`: its exit code, as bash's where it did
    /// not start (127, 126) with the reason in `out`; stopped, the run ends.
    fn step(&self, mut command: Command, out: &Path) -> Result<u8> {
        let file = File::create(out).with_context(|| format!("{} not made", out.display()))?;
        let errors = file.try_clone().context("the output not shared")?;
        match steps::run(command.stdout(file).stderr(errors), None) {
            Ok(Outcome::Stopped) => Err(self.stopped()),
            Ok(outcome) => Ok(outcome.code()),
            Err(error) => match steps::not_started(&error) {
                Some(code) => {
                    fs::write(out, format!("{error:#}\n"))
                        .with_context(|| format!("{} not written", out.display()))?;
                    Ok(code)
                }
                None => Err(error),
            },
        }
    }

    fn go(&mut self, flags: &Flags) -> Result<u8> {
        if self.mac != self.settings.run_mac {
            let why = format!(
                "on {}, the runs are on {} (the project's settings)",
                self.mac, self.settings.run_mac
            );
            return Err(self.refuse(&why));
        }
        let mut tools = vec!["cargo", "cargo-nextest", "cargo-audit"];
        if self.settings.npm {
            tools.push("npm");
        }
        let missing: Vec<&str> = tools
            .into_iter()
            .filter(|tool| !steps::on_path(tool))
            .collect();
        if !missing.is_empty() {
            let why = format!(
                "not on the PATH: {} (a login shell has them: bash -lc)",
                missing.join(" ")
            );
            return Err(self.refuse(&why));
        }

        let lock_at = lock::run_lock(&self.root);
        let lock = fs::create_dir_all(lock::ci_dir(&self.root))
            .map_err(anyhow::Error::from)
            .and_then(|()| Lock::wait(&lock_at));
        let _lock = match lock {
            Ok(Some(lock)) => lock,
            Ok(None) => return Err(self.stopped()),
            Err(error) => {
                eprintln!("shared-ci run: {error:#}");
                let why = format!("the lock {} could not be taken", lock_at.display());
                return Err(self.refuse(&why));
            }
        };
        if git(&self.root, &["diff", "--quiet", "HEAD"]).is_err() {
            return Err(self.refuse("the checkout has changes; run in a checkout of its own"));
        }
        let fetched = git(
            &self.root,
            &["fetch", "-q", "origin", &self.branch, self.settings.main],
        )
        .and_then(|_| {
            git(
                &self.root,
                &["checkout", "-q", "--force", "--detach", &self.full],
            )
        });
        if let Err(error) = fetched {
            eprintln!("shared-ci run: {error:#}");
            let why = format!("the fetch or the checkout of {} failed", self.hash);
            return Err(self.refuse(&why));
        }
        fs::create_dir_all(&self.out_dir)
            .with_context(|| format!("{} not made", self.out_dir.display()))?;

        // Checked under the lock: a run that marked the hash meanwhile is seen.
        let carried = match &flags.carry {
            Some((from, why)) => Some((self.carry_from(from)?, why.clone())),
            None => None,
        };
        if let Some((from, why)) = carried {
            self.line("suite", Verdict::Carried, &format!("from {from}, {why}"))?;
            self.advisories()?;
            let verdict = if self.red {
                format!("red: advisories, carried from {from}, {why}")
            } else {
                format!("green: carried from {from}, {why}")
            };
            self.mark(&verdict, &self.kept_lines(false))?;
            return Ok(u8::from(self.red));
        }

        if self.settings.npm {
            let out = self.kept("npm");
            let mut npm = self.command("npm");
            npm.args(["ci", "--no-audit", "--no-fund"]);
            if self.step(npm, &out)? != 0 {
                return Err(self.refuse(&format!("npm ci failed ({})", out.display())));
            }
        }

        let out = self.kept("suite");
        let name = self.root.file_name().unwrap_or_default().to_string_lossy();
        let database = env::var("TEST_DATABASE_URL")
            .unwrap_or_else(|_| format!("sqlite:///tmp/{name}-test.sqlite?mode=rwc"));
        let mut suite = self.command("cargo");
        suite
            .args(["nextest", "run", "--workspace"])
            .env("TEST_DATABASE_URL", database);
        let status = self.step(suite, &out)?;
        self.tested("suite", &out, status)?;

        if !self.settings.wasm_tests.is_empty() {
            self.wasm()?;
        }

        if self.settings.npm {
            self.lint()?;
        }

        if let Some(app) = self.settings.app
            && self.app_changed(flags.app, app)
        {
            let out = self.kept("app");
            let mut tests = self.command("cargo");
            tests
                .args(["nextest", "run", "--no-fail-fast"])
                .current_dir(self.root.join(app));
            let status = self.step(tests, &out)?;
            self.tested("app", &out, status)?;
            if let Some(tauri) = self.settings.tauri {
                self.units(app, &tauri)?;
            }
        }
        if let Some(native) = self.settings.native {
            self.native_units(&native, flags.app)?;
        }

        self.advisories()?;

        // A browser change is green only with its own lane run: the tests its
        // lane note names where no --lane was given, else a red line.
        let browser = self.browser_changed();
        let note = if browser {
            notes::lane_note(&self.root, &self.full)
        } else {
            None
        };
        let mut lane = flags.lane.clone();
        if lane == Lane::None && browser {
            match &note {
                Some(filter) => lane = Lane::of(filter),
                None => {
                    let ci_lane = self.settings.lane.unwrap_or_default();
                    let words = format!(
                        "{LANE_NOT_RUN}: name its tests, cargo xtask push {} --lane '<part of a test's name>'",
                        self.branch
                    );
                    self.line(ci_lane, Verdict::Red, &words)?;
                }
            }
        }
        if let Some(ci_lane) = self.settings.lane
            && lane != Lane::None
        {
            self.lane(ci_lane, &lane)?;
        }

        let lines = self.kept_lines(lane != Lane::None);
        let ran = lines
            .iter()
            .map(|line| match filter_of(line) {
                "" => field(line, 5).to_owned(),
                filter => format!("{} ({filter})", field(line, 5)),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let verdict = if lines.iter().any(|line| field(line, 7) == "red:") {
            format!("red: {ran}")
        } else if let Some(pending) = note.filter(|wanted| !filter_ran(wanted, &lines)) {
            format!("waiting: {ran}; the lane note's filter {pending} not run")
        } else {
            format!("green: {ran}")
        };
        self.mark(&verdict, &lines)?;
        // The exit says the mark, a red line kept from an earlier run too.
        Ok(u8::from(verdict.starts_with("red:")))
    }

    /// A carry's source checked (`carry::checked`): its short hash.
    fn carry_from(&self, from: &str) -> Result<String> {
        carry::checked(&self.root, self.settings, from, &self.full, &self.hash)
            .map_err(|carry::Refused(code, words)| halt(code, &words))
    }

    /// A nextest run's line from its output and exit: green where it ran
    /// tests, none failed and it exited 0; a red one names the tests that
    /// failed.
    fn tested(&mut self, run: &str, out: &Path, status: u8) -> Result<()> {
        let output = read(out);
        let Some(counts) = nextest::counts(&output) else {
            return self.line(
                run,
                Verdict::Red,
                &format!("did not run, nextest left no summary ({})", out.display()),
            );
        };
        let said = format!(
            "{} passed, {} flaky, {} failed",
            counts.passed, counts.flaky, counts.failed
        );
        if status == 0 && counts.failed == 0 && counts.passed + counts.flaky > 0 {
            self.line(run, Verdict::Green, &said)
        } else {
            let names = nextest::failed_names(&output);
            let names = if names.is_empty() {
                names
            } else {
                format!("; {names}")
            };
            self.line(
                run,
                Verdict::Red,
                &format!("{said}{names} ({})", out.display()),
            )
        }
    }

    /// The phones' own unit tests (`Tauri.units`), a line each: Swift's by
    /// `xcodebuild test` on its Simulator, Kotlin's by Gradle on the JVM,
    /// on the SDK and the Java the app's Android build takes.
    fn units(&mut self, app: &str, tauri: &crate::Tauri) -> Result<()> {
        if let Some((project, scheme, simulator)) = tauri.units.ios {
            let project = self.root.join(app).join(project);
            self.ios_unit("ios-unit", &project, scheme, simulator)?;
        }
        if let Some(task) = tauri.units.android {
            // wry's Kotlin, which the tests compile against, is written by
            // the app's Android build alone (never committed, never Gradle's).
            let here = self.root.join(app);
            let made = lanes::in_build_turn(&self.root, || {
                crate::app_for::android_build(&here, tauri, "http://localhost")
                    .map_err(crate::app_for::Failed::said)
            });
            match made {
                Ok(()) => {}
                Err(said) if said == lanes::STOPPED => return Err(self.stopped()),
                Err(said) => {
                    return self.line(
                        "android-unit",
                        Verdict::Red,
                        &format!("the app's Android build failed: {said}"),
                    );
                }
            }
            let android = self.root.join(app).join("gen/android");
            self.android_unit("android-unit", &android, task, tauri.java)?;
        }
        Ok(())
    }

    /// The native apps' own unit tests (`Native`), where a path of theirs
    /// changed or the `--app` flag says so: the same runs as the Tauri
    /// app's, from the project's root.
    fn native_units(&mut self, native: &crate::Native, flag: Option<bool>) -> Result<()> {
        if !flag.unwrap_or_else(|| self.changed_from_main(native.paths)) {
            return Ok(());
        }
        if let Some((project, scheme, simulator)) = native.ios {
            let project = self.root.join(project);
            self.ios_unit("native-ios-unit", &project, scheme, simulator)?;
        }
        if let Some((gradle, task, java)) = native.android {
            let gradle = self.root.join(gradle);
            self.android_unit("native-android-unit", &gradle, task, java)?;
        }
        Ok(())
    }

    /// Swift's unit tests by `xcodebuild test` on their Simulator, a line.
    fn ios_unit(&mut self, run: &str, project: &Path, scheme: &str, simulator: &str) -> Result<()> {
        let out = self.kept(run);
        let mut tests = self.command("xcodebuild");
        tests
            .args(["test", "-project"])
            .arg(project)
            .args(["-scheme", scheme, "-destination"])
            .arg(format!("platform=iOS Simulator,name={simulator}"));
        let status = self.step(tests, &out)?;
        let counts = units::xcode_counts(&read(&out));
        self.unit_line(run, &out, status, counts)
    }

    /// Kotlin's unit tests by the Gradle project's own wrapper on the JVM,
    /// the SDK and the Java the Android builds take, a line.
    fn android_unit(&mut self, run: &str, gradle: &Path, task: &str, java: u32) -> Result<()> {
        let out = self.kept(run);
        let java = lanes::set("JAVA_HOME").unwrap_or_else(|| crate::app_for::java_home(java));
        let mut tests = self.command(gradle.join("gradlew"));
        tests
            .arg("-p")
            .arg(gradle)
            .arg(task)
            .env("ANDROID_HOME", lanes::android_sdk())
            .env("JAVA_HOME", java);
        let results = gradle.join("app/build/test-results").join(task);
        // An earlier build's results never counted as this one's.
        if results.exists() {
            fs::remove_dir_all(&results)
                .with_context(|| format!("{} not removed", results.display()))?;
        }
        let status = self.step(tests, &out)?;
        let counts = units::gradle_counts(&results);
        self.unit_line(run, &out, status, counts)
    }

    /// A phone's unit tests' line: green with tests run, none failed, exit 0.
    fn unit_line(
        &mut self,
        run: &str,
        out: &Path,
        status: u8,
        counts: Option<(u32, u32)>,
    ) -> Result<()> {
        match counts {
            Some((passed, 0)) if status == 0 && passed > 0 => self.line(
                run,
                Verdict::Green,
                &format!("{passed} passed, 0 flaky, 0 failed"),
            ),
            Some((passed, failed)) => self.line(
                run,
                Verdict::Red,
                &format!(
                    "{passed} passed, 0 flaky, {failed} failed, exit {status} ({})",
                    out.display()
                ),
            ),
            None => self.line(
                run,
                Verdict::Red,
                &format!(
                    "did not run, no test count, exit {status} ({})",
                    out.display()
                ),
            ),
        }
    }

    /// The browser half's own tests in headless Chrome (`wasm`): green
    /// where tests ran, none failed and cargo exited 0; red with the failed
    /// tests' names, or with why no runner was found.
    fn wasm(&mut self) -> Result<()> {
        let runner = match wasm::runner(&self.root) {
            Ok(runner) => runner,
            Err(why) => {
                return self.line("wasm", Verdict::Red, &format!("no test runner: {why}"));
            }
        };
        let out = self.kept("wasm");
        let mut tests = self.command("cargo");
        tests
            .args(wasm::args(self.settings))
            .env(wasm::RUNNER, &runner)
            .env("CHROMEDRIVER", lanes::chromedriver());
        let status = self.step(tests, &out)?;
        let output = read(&out);
        match wasm::counts(&output) {
            Some((passed, 0)) if status == 0 && passed > 0 => self.line(
                "wasm",
                Verdict::Green,
                &format!("{passed} passed, 0 flaky, 0 failed"),
            ),
            Some((passed, failed)) => {
                let names = wasm::failed_names(&output);
                let names = if names.is_empty() {
                    names
                } else {
                    format!("; {names}")
                };
                self.line(
                    "wasm",
                    Verdict::Red,
                    &format!(
                        "{passed} passed, 0 flaky, {failed} failed, exit {status}{names} ({})",
                        out.display()
                    ),
                )
            }
            None => self.line(
                "wasm",
                Verdict::Red,
                &format!("did not run, no test summary ({})", out.display()),
            ),
        }
    }

    /// The JS and CSS lint, node's runner's counts and the failing tests'
    /// names (`✖ <name> (1.2ms)`).
    fn lint(&mut self) -> Result<()> {
        let out = self.kept("lint");
        let mut lint = self.command("npm");
        lint.args(["run", "lint"]);
        let status = self.step(lint, &out)?;
        let output = read(&out);
        let last = |mark: &str| {
            output
                .lines()
                .rev()
                .filter_map(|line| line.strip_prefix(mark))
                .find(|count| !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()))
                .map(str::to_owned)
        };
        let (passed, failed) = (last("ℹ pass "), last("ℹ fail "));
        let failed_count = failed.as_deref().unwrap_or("0");
        // Green only with a pass count, no fail count and exit 0.
        match passed {
            Some(passed) if status == 0 && failed_count == "0" => self.line(
                "lint",
                Verdict::Green,
                &format!("{passed} passed, 0 flaky, {failed_count} failed"),
            ),
            passed => {
                let mut names: Vec<&str> = output.lines().filter_map(js_failed).collect();
                names.sort_unstable();
                names.dedup();
                let names = if names.is_empty() {
                    String::new()
                } else {
                    format!("; {}", names.join(","))
                };
                let passed = passed.as_deref().unwrap_or("0");
                self.line(
                    "lint",
                    Verdict::Red,
                    &format!("{passed} passed, 0 flaky, {failed_count} failed, exit {status}{names} ({})", out.display()),
                )
            }
        }
    }

    /// Whether the app's tests run: on its flag, else where the branch
    /// changed its folder or a file outside it they read.
    fn app_changed(&self, flag: Option<bool>, app: &str) -> bool {
        if let Some(flag) = flag {
            return flag;
        }
        let Ok(base) = git(
            &self.root,
            &[
                "merge-base",
                &format!("origin/{}", self.settings.main),
                "HEAD",
            ],
        ) else {
            return true;
        };
        if git(
            &self.root,
            &["diff", "--quiet", &base, "HEAD", "--", &format!("{app}/")],
        )
        .is_err()
        {
            return true;
        }
        !self.settings.app_sources.is_empty()
            && self.changed_since(&base, self.settings.app_sources)
    }

    /// Whether the branch changed one of `paths` since it left main; every
    /// path where there is no main to compare with.
    fn changed_from_main(&self, paths: &[&str]) -> bool {
        git(
            &self.root,
            &[
                "merge-base",
                &format!("origin/{}", self.settings.main),
                "HEAD",
            ],
        )
        .map_or(true, |base| self.changed_since(&base, paths))
    }

    /// Whether the branch changed a browser path since it left main.
    fn browser_changed(&self) -> bool {
        if self.settings.lane.is_none() || self.settings.browser_paths.is_empty() {
            return false;
        }
        git(
            &self.root,
            &[
                "merge-base",
                &format!("origin/{}", self.settings.main),
                "HEAD",
            ],
        )
        .is_ok_and(|base| self.changed_since(&base, self.settings.browser_paths))
    }

    /// Whether a file changed since `base` matches one of `globs`.
    fn changed_since(&self, base: &str, globs: &[&str]) -> bool {
        git(
            &self.root,
            &["diff", "--no-renames", "--name-only", base, "HEAD"],
        )
        .is_ok_and(|changed| changed.lines().any(|path| glob::any(globs, path)))
    }

    /// The advisories' line.
    fn advisories(&mut self) -> Result<()> {
        let out = self.kept("advisories");
        match advisories::judged(&self.root, self.settings, &out) {
            Some((verdict, words)) => self.line("advisories", verdict, &words),
            None => Err(self.stopped()),
        }
    }

    /// The project's lane, its whole or a filter's tests: the lane's own
    /// lines, a filter named in each.
    fn lane(&mut self, ci_lane: &str, lane: &Lane) -> Result<()> {
        let out = self.kept(ci_lane);
        let script = steps::project_command(&self.root, self.settings.lane_command)
            .context("no lane command in the project's settings (lane_command)")?;
        let mut script = self.dressed(script);
        script.arg(ci_lane);
        if let Lane::Filter(filter) = lane {
            script.arg(filter);
        }
        let status = self.step(script, &out)?;
        let filter = match lane {
            Lane::Filter(filter) => format!("; filter {filter}"),
            _ => String::new(),
        };
        let lanes = nextest::lanes_judged(&read(&out), &self.root);
        if lanes.is_empty() {
            let words = format!(
                "did not run, the lane said no word, exit {status}{filter} ({})",
                out.display()
            );
            self.line(ci_lane, Verdict::Red, &words)?;
        }
        for judged in lanes {
            let mut words = format!("{}{filter}", judged.words);
            if judged.verdict != Verdict::Green {
                words = format!("{words} ({})", out.display());
            }
            self.line(&judged.lane, judged.verdict, &words)?;
        }
        Ok(())
    }

    /// The run lines the mark keeps: an earlier run's, this run's taking
    /// the place of one of the same part and filter; an earlier "its lane
    /// not run" gone once this run ran a lane.
    fn kept_lines(&self, lane_ran: bool) -> Vec<String> {
        let gone = format!(" red: {LANE_NOT_RUN}");
        let earlier = notes::lines_of(&self.root, &self.full)
            .into_iter()
            .filter(|line| !lane_ran || !line.contains(&gone));
        notes::latest(earlier.chain(self.said.iter().cloned()))
    }

    /// The hash's verdict marked on it.
    fn mark(&self, verdict: &str, lines: &[String]) -> Result<()> {
        notes::mark(&self.root, &self.full, verdict, lines)
            .map_err(|_| halt(1, &format!("the verdict not marked on {}", self.hash)))
    }
}

/// Whether a kept line ran the lane note's filter (`all`: the whole lane).
fn filter_ran(wanted: &str, lines: &[String]) -> bool {
    lines.iter().any(|line| {
        let filter = filter_of(line);
        if wanted == "all" {
            filter.is_empty()
                && !matches!(
                    field(line, 5),
                    "suite"
                        | "wasm"
                        | "lint"
                        | "app"
                        | "ios-unit"
                        | "android-unit"
                        | "native-ios-unit"
                        | "native-android-unit"
                        | "advisories"
                )
        } else {
            filter == wanted
        }
    })
}

/// The name node's runner gives a failing test: `✖ <name> (1.2ms)`.
fn js_failed(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches(' ').strip_prefix("✖ ")?;
    let (name, time) = rest.rsplit_once(" (")?;
    let time = time.strip_suffix(')')?;
    let number = time.strip_suffix("ms").or_else(|| time.strip_suffix('s'))?;
    (!number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && !name.is_empty())
    .then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failing_js_test_is_named_by_nodes_mark() {
        assert_eq!(js_failed("  ✖ reads a lock (1.2ms)"), Some("reads a lock"));
        assert_eq!(js_failed("✖ slow one (3s)"), Some("slow one"));
        assert_eq!(js_failed("✔ passes (1ms)"), None);
        assert_eq!(js_failed("✖ no time"), None);
    }

    #[test]
    fn the_flags_are_read_and_a_wrong_one_refused() {
        let words = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        let read = flags(&words(&[
            "abc",
            "e9t1-x",
            "--no-app",
            "--lane",
            "moves",
            "--carried-from",
            "def",
            "a",
            "doc",
        ]))
        .expect("read");
        assert_eq!(read.app, Some(false));
        assert_eq!(read.lane, Lane::Filter("moves".to_owned()));
        assert_eq!(read.carry, Some(("def".to_owned(), "a doc".to_owned())));
        for wrong in [
            &["abc"][..],
            &["abc", "b", "--lane"],
            &["abc", "b", "--carried-from", "def"],
            &["abc", "b", "--fast"],
        ] {
            assert!(flags(&words(wrong)).is_none(), "{wrong:?}");
        }
    }
}
