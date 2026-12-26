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
//!   browser path (waiting where it has none), else none.
//! - `<branch>` main's own name: what changed is read from main's last own
//!   green run, and the lane runs once with every filter its branches'
//!   notes named since, waiting where `--lane` left them out (`main_again`).
//! - `--carried-from <hash> <why>`: no tests run, the suite's line carried
//!   from an earlier hash a run of its own marked green, its ancestor, with
//!   nothing changed since outside the carry paths and no test changed.
//!
//! One run a checkout at a time, the next waiting on the lock, and two a Mac,
//! whatever their projects (`turns`; a carry takes no turn). The hash and
//! main fetched, the hash checked out, its npm packages installed, then
//! `check`'s checks on the commit, the
//! suite, the wasm tests, the lint, the app's Rust tests, the phones' and
//! the native apps' unit tests, the advisories and the lane, each run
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
    io::Write as _,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use anyhow::{Context, Result};

use crate::{
    Settings, advisories, carry, check,
    git::{self, git},
    glob,
    hop::{self, Hop},
    lanes,
    lock::{self, Lock},
    log::{self, Verdict},
    main_again,
    nextest::{self, read},
    notes::{self, LANE_NOT_RUN, Mark, field, filter_of},
    running,
    steps::{self, Outcome},
    turns, units, wasm,
};

const USAGE: &str = "usage: cargo xtask run <hash> <branch> [--on <host>] [--app|--no-app] [--lane none|all|<filter>] [--carried-from <hash> <why>], from its checkout";

/// How long one step may take before it is stopped and red: a hung test
/// would hold the checkout and its watcher for good. CI_STEP_SECONDS is the
/// tests'.
const STEP_WITHIN: Duration = Duration::from_secs(60 * 60);
/// The same for the lane, a whole bar maybe.
const LANE_WITHIN: Duration = Duration::from_secs(3 * 60 * 60);
/// What cargo and rustup read from the folder they start in.
const CARGO_READS: [&str; 3] = [".cargo", "rust-toolchain", "rust-toolchain.toml"];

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
    /// The tests with one of these in their name.
    Filters(Vec<String>),
}

impl Lane {
    fn of(word: &str) -> Self {
        match word {
            "none" => Self::None,
            "all" => Self::All,
            filter => Self::Filters(vec![filter.to_owned()]),
        }
    }

    /// The tests of several branches' filters, in one lane run.
    fn of_all(filters: Vec<String>) -> Self {
        if filters.is_empty() {
            Self::None
        } else if filters.iter().any(|filter| filter == "all") {
            Self::All
        } else {
            Self::Filters(filters)
        }
    }
}

/// A run's words.
struct Flags {
    hash: String,
    branch: String,
    app: Option<bool>,
    /// `--lane`: `none` said, the lane note's tests left out too.
    lane: Option<Lane>,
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
        lane: None,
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
                let (lane, after) = rest
                    .split_first()
                    .filter(|(lane, _)| notes::is_filter(lane))?;
                flags.lane = Some(Lane::of(lane));
                rest = after;
            }
            // The reason is every word after the hash, as a shell over ssh splits it.
            "--carried-from" => {
                let (from, why) = rest.split_first()?;
                // A carry runs no test: a flag that asks for one is a mistake.
                if from.is_empty() || why.is_empty() || flags.lane.is_some() || flags.app.is_some()
                {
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
    let Some(mut flags) = args.get(1..).and_then(flags) else {
        eprintln!("{USAGE}");
        return Ok(2);
    };
    if let Some(host) = &flags.on {
        return Ok(started_on(settings, host, &flags, args));
    }
    let root = git::root().map_err(|error| halt(2, &format!("{error:#}")));
    let outcome = root.and_then(|root| {
        // A name (HEAD) means what it means here, not in the run repo.
        let mut args = args.to_vec();
        if let Ok(full) = git::full_hash(&root, &flags.hash) {
            flags.hash.clone_from(&full);
            args[1] = full.into();
        }
        let root = in_run_repo(settings, root);
        fetched_for_hop(&root, &flags);
        match hop::to(&root, &args)? {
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
    /// Main's own run: the main its changes are read from (`main_again`).
    since: Option<String>,
}

impl<'a> Run<'a> {
    fn start(settings: &'a Settings, root: PathBuf, flags: Flags) -> Result<u8> {
        if flags.app == Some(true) && settings.app.is_none() {
            return Err(halt(2, "--app, but no app in the project's settings (app)"));
        }
        let lane = flags.lane.as_ref().is_some_and(|lane| *lane != Lane::None);
        if lane && settings.lane.is_none() {
            return Err(halt(
                2,
                "--lane, but no lane in the project's settings (lane)",
            ));
        }
        if lane && settings.lane_command.is_empty() {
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
            since: None,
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

    /// A start that failed: its red `run` line, and nothing after it; a
    /// stop where one came, which ends git's child too.
    fn refuse(&mut self, why: &str) -> anyhow::Error {
        if steps::stopped() {
            return self.stopped();
        }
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
        turns::given(&mut command)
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
    /// not start (127, 126) with the reason in `out`; stopped, the run ends;
    /// still going after `STEP_WITHIN`, stopped alone, 124.
    fn step(&self, command: Command, out: &Path) -> Result<u8> {
        self.step_within(command, out, STEP_WITHIN, steps::run)
    }

    /// `step` with a time of its own, run by `run`.
    fn step_within(
        &self,
        mut command: Command,
        out: &Path,
        within: Duration,
        run: steps::Runner,
    ) -> Result<u8> {
        let within = lanes::set("CI_STEP_SECONDS")
            .and_then(|seconds| seconds.parse().ok())
            .map_or(within, Duration::from_secs);
        let mut file = File::create(out).with_context(|| format!("{} not made", out.display()))?;
        let shared = || file.try_clone().context("the output not shared");
        match run(command.stdout(shared()?).stderr(shared()?), Some(within)) {
            Ok(Outcome::Stopped) => Err(self.stopped()),
            Ok(outcome @ Outcome::OutOfTime) => {
                writeln!(
                    file,
                    "shared-ci run: stopped after {} seconds",
                    within.as_secs()
                )
                .with_context(|| format!("{} not written", out.display()))?;
                Ok(outcome.code())
            }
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
        self.checked_out()?;
        let ran = self.at_the_hash(flags);
        self.off_its_config();
        ran
    }

    /// The checkout back on main where the hash's cargo config or toolchain
    /// is not main's: cargo and rustup read both from the folder they start
    /// in, the watcher's next pass too, which a broken one would stop.
    fn off_its_config(&self) {
        let main = format!("origin/{}", self.settings.main);
        let mut differ = vec!["diff", "--quiet", main.as_str(), "HEAD", "--"];
        differ.extend(CARGO_READS);
        if git(&self.root, &differ).is_ok() || !running::on_the_tree(&self.root).is_empty() {
            return;
        }
        if let Err(error) = git(
            &self.root,
            &["checkout", "-q", "--force", "--detach", &main],
        ) {
            eprintln!(
                "shared-ci run: the checkout left at {}: {error:#}",
                self.hash
            );
        }
    }

    /// The hash checked out, under the checkout's lock; refused over changes
    /// someone left there.
    fn checked_out(&mut self) -> Result<()> {
        let fetched = git(
            &self.root,
            &["fetch", "-q", "origin", &self.branch, self.settings.main],
        );
        // Right before the checkout: no lane starts on a tree about to move.
        match running::none_left(&self.root) {
            Ok(()) => {}
            Err(said) if said == lanes::STOPPED => return Err(self.stopped()),
            Err(said) => return Err(self.refuse(&said)),
        }
        if git(&self.root, &["diff", "--quiet", "HEAD"]).is_err() {
            return Err(self.refuse("the checkout has changes; run in a checkout of its own"));
        }
        let fetched = fetched.and_then(|_| {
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
        Ok(())
    }

    /// The checked out hash's runs, a line each, and its mark.
    fn at_the_hash(&mut self, flags: &Flags) -> Result<u8> {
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
                Mark::Red.verdict(&format!("advisories, carried from {from}, {why}"))
            } else {
                Mark::Carried.verdict(&format!("from {from}, {why}"))
            };
            self.mark(&verdict, &self.kept_lines(false))?;
            return Ok(u8::from(self.red));
        }

        if self.branch == self.settings.main {
            self.since = main_again::since(&self.root, &self.full);
        }

        // The checkout's lock first, then the Mac's turn: a run that waits
        // for its checkout holds none.
        let user = format!("run {} {}", self.hash, self.branch);
        let _turn = match turns::one(&self.root, &user) {
            Ok(turn) => turn,
            Err(said) if said == lanes::STOPPED => return Err(self.stopped()),
            Err(said) => return Err(self.refuse(&format!("no turn on this Mac: {said}"))),
        };

        if self.settings.npm {
            let out = self.kept("npm");
            let mut npm = self.command("npm");
            npm.args(["ci", "--no-audit", "--no-fund"]);
            if self.step(npm, &out)? != 0 {
                return Err(self.refuse(&format!("npm ci failed ({})", out.display())));
            }
        }

        self.check()?;

        let out = self.kept("suite");
        let name = self.root.file_name().unwrap_or_default().to_string_lossy();
        let database = env::var("TEST_DATABASE_URL")
            .unwrap_or_else(|_| format!("sqlite:///tmp/{name}-test.sqlite?mode=rwc"));
        let mut suite = self.command("cargo");
        suite
            .args(["nextest", "run", "--locked", "--workspace"])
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
                .args(["nextest", "run", "--locked", "--no-fail-fast"])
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
        // lane note names where no --lane was given; with none it waits, one
        // that says `none` too: a note never turns a browser change green.
        let browser = browser_changed(&self.root, self.settings, &self.full);
        let since = self.since.as_ref().filter(|_| self.settings.lane.is_some());
        if browser || since.is_some() {
            notes::lanes_fetched(&self.root, "origin").ok();
        }
        // Main's own run: what its branches named since its last one.
        let named = match since {
            Some(since) => main_again::filters(&self.root, since, &self.full),
            None => notes::lane_filter(&self.root, &self.full)
                .filter(|_| browser)
                .into_iter()
                .collect(),
        };
        let note = (!named.is_empty()).then(|| named.join(","));
        // `--lane none`: the note's tests wait for a run of their own.
        let lane = flags.lane.clone().unwrap_or_else(|| Lane::of_all(named));
        let unnamed = browser && note.is_none() && lane == Lane::None;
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
        let red = lines.iter().any(|line| field(line, 7) == "red:");
        let verdict = if red {
            Mark::Red.verdict(&ran)
        } else if let Some(pending) = note.filter(|wanted| !notes::filter_ran(wanted, &lines)) {
            Mark::Waiting.verdict(&format!("{ran}; the lane note's filter {pending} not run"))
        } else if unnamed {
            // `push` refuses `none` on one, so a main behind the remote's here.
            let behind = if notes::lane_noted(&self.root, &self.full) {
                format!(
                    " (its lane note says none: is {} here behind?)",
                    self.settings.main
                )
            } else {
                String::new()
            };
            Mark::Waiting.verdict(&format!(
                "{ran}; a browser change, its test not named{behind}: {}",
                notes::name_its_test(&self.branch)
            ))
        } else {
            Mark::Green.verdict(&ran)
        };
        self.mark(&verdict, &lines)?;
        // The exit says the mark, a red line kept from an earlier run too.
        Ok(u8::from(red))
    }

    /// A carry's source checked (`carry::checked`): its short hash.
    fn carry_from(&self, from: &str) -> Result<String> {
        // A fetch that fails leaves the notes this checkout has.
        notes::lanes_fetched(&self.root, "origin").ok();
        carry::checked(&self.root, self.settings, from, &self.full, &self.hash)
            .map_err(|carry::Refused(code, words)| halt(code, &words))
    }

    /// `check`'s checks on the commit itself, so none merges unchecked: each
    /// run whatever the one before found, one line for them all, a red one's
    /// output in `check-<check>.txt`.
    fn check(&mut self) -> Result<()> {
        let since = self.since.as_deref();
        let plan = match check::plan(&self.root, self.settings, check::Tree::Commit, since) {
            Ok(plan) => plan,
            Err(_) if steps::stopped() => return Err(self.stopped()),
            Err(error) => {
                let words = format!(
                    "did not run: {}",
                    lanes::last_lines(&format!("{error:#}"), 1)
                );
                return self.line("check", Verdict::Red, &words);
            }
        };
        let mut green = plan.green;
        let mut red = Vec::new();
        for found in plan.red {
            let out = self.kept(&format!("check-{}", found.name));
            let mut lines = found.each;
            lines.push(found.why);
            fs::write(&out, lines.join("\n") + "\n")
                .with_context(|| format!("{} not written", out.display()))?;
            red.push(format!("{} ({})", found.name, out.display()));
        }
        for check in plan.checks {
            let out = self.kept(&format!("check-{}", check.name));
            let (program, args) = check.command.split_first().context("an empty check")?;
            let mut command = self.command(program);
            command.args(args).current_dir(&check.dir);
            match self.step(command, &out)? {
                0 => green.push(check.name),
                status => red.push(format!("{}, exit {status} ({})", check.name, out.display())),
            }
        }
        if red.is_empty() {
            self.line("check", Verdict::Green, &green.join(" "))
        } else {
            self.line("check", Verdict::Red, &red.join(", "))
        }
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
                &format!(
                    "did not run, nextest left no summary{} ({})",
                    if status == 124 { ", out of time" } else { "" },
                    out.display()
                ),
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
                        // Its last line, which names the log: a line of the
                        // results log and the mark is one line.
                        &format!(
                            "the app's Android build failed: {}",
                            lanes::last_lines(&said, 1)
                        ),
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
        if !flag.unwrap_or_else(|| self.changed(native.paths)) {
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

    /// Swift's unit tests by `xcodebuild test` on their Simulator, claimed as
    /// a lane claims it, a line.
    fn ios_unit(&mut self, run: &str, project: &Path, scheme: &str, simulator: &str) -> Result<()> {
        let out = self.kept(run);
        let device = lanes::Given::Simulator(simulator.to_owned());
        let _claim = match lanes::wait_for_claim(&device, &lanes::holder(&self.root, run)) {
            Ok(claim) => claim,
            Err(said) if said == lanes::STOPPED => return Err(self.stopped()),
            Err(said) => {
                return self.line(run, Verdict::Red, &format!("did not run: {said}"));
            }
        };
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
        let java = crate::app_for::java_home(java);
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
        // Green only with a test passed, no fail count and exit 0.
        match passed {
            Some(passed) if status == 0 && failed_count == "0" && passed != "0" => self.line(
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
        let folder = format!("{app}/*");
        let mut paths = vec![folder.as_str()];
        paths.extend(self.settings.app_sources);
        self.changed(&paths)
    }

    /// Whether the hash changed a file one of `globs` matches: a branch's
    /// since it left main, main's own since its last own run.
    fn changed(&self, globs: &[&str]) -> bool {
        match &self.since {
            Some(since) => changed_since(&self.root, since, &self.full, globs),
            None => changed_from_main(&self.root, self.settings, &self.full, globs),
        }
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
        if let Lane::Filters(filters) = lane {
            script.args(either(filters));
        }
        let status = self.step_within(script, &out, LANE_WITHIN, steps::run_lane)?;
        let filter = match lane {
            Lane::Filters(filters) => format!("; filter {}", filters.join(",")),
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
        // Its exit counts too: red under green words alone is still red.
        let unsaid = status != 0 && lanes.iter().all(|lane| lane.verdict == Verdict::Green);
        for judged in lanes {
            let (verdict, exit) = if unsaid {
                (Verdict::Red, format!(", exit {status}"))
            } else {
                (judged.verdict, String::new())
            };
            let mut words = format!("{}{exit}{filter}", judged.words);
            if verdict != Verdict::Green {
                words = format!("{words} ({})", out.display());
            }
            self.line(&judged.lane, verdict, &words)?;
        }
        Ok(())
    }

    /// The run lines the mark keeps: an earlier run's, this run's taking
    /// the place of one of the same part and filter; an earlier "its lane
    /// not run" gone once this run ran a lane, and on main every filter's,
    /// whose names are others once an older main has its own run.
    fn kept_lines(&self, lane_ran: bool) -> Vec<String> {
        let gone = format!(" red: {LANE_NOT_RUN}");
        let is_gone = |line: &String| {
            line.contains(&gone) || (self.since.is_some() && !filter_of(line).is_empty())
        };
        let earlier = notes::lines_of(&self.root, &self.full)
            .into_iter()
            .filter(|line| !(lane_ran && is_gone(line)));
        notes::latest(earlier.chain(self.said.iter().cloned()))
    }

    /// The hash's verdict marked on it, where the checkout is still at it.
    fn mark(&mut self, verdict: &str, lines: &[String]) -> Result<()> {
        if git::full_hash(&self.root, "HEAD").ok().as_deref() != Some(&*self.full) {
            let at = git::short(&self.root, "HEAD").unwrap_or_else(|_| "no commit".to_owned());
            let why = format!("the checkout moved to {at} meanwhile, nothing marked");
            return Err(self.refuse(&why));
        }
        notes::mark(&self.root, &self.full, verdict, lines)
            .map_err(|_| halt(1, &format!("the verdict not marked on {}", self.hash)))
    }
}

/// The words by which nextest runs the tests of any one filter: it takes any
/// of several names, or of several expressions, but beside an expression a
/// name only narrows it, so there each name is made one.
fn either(filters: &[String]) -> Vec<String> {
    let is_expression = |filter: &String| filter.starts_with('-');
    if !filters.iter().any(is_expression) {
        return filters.to_vec();
    }
    let as_expression = |filter: &String| {
        if is_expression(filter) {
            return filter.clone();
        }
        let name = filter.replace(')', "\\)").replace(',', "\\,");
        format!("--filterset=test(~{name})")
    };
    filters.iter().map(as_expression).collect()
}

/// Whether `full` changed a file one of `globs` matches since it left main;
/// yes where git cannot say.
fn changed_from_main(root: &Path, settings: &Settings, full: &str, globs: &[&str]) -> bool {
    git(
        root,
        &["merge-base", &format!("origin/{}", settings.main), full],
    )
    .map_or(true, |base| changed_since(root, &base, full, globs))
}

/// Whether a file one of `globs` matches differs from `base` to `full`; yes
/// where git cannot say.
fn changed_since(root: &Path, base: &str, full: &str, globs: &[&str]) -> bool {
    git(root, &["diff", "--no-renames", "--name-only", base, full]).map_or(true, |changed| {
        changed.lines().any(|path| glob::any(globs, path))
    })
}

/// Whether `full` changed a browser path since it left main.
pub fn browser_changed(root: &Path, settings: &Settings, full: &str) -> bool {
    settings.lane.is_some()
        && !settings.browser_paths.is_empty()
        && changed_from_main(root, settings, full, settings.browser_paths)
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
    fn a_name_beside_an_expression_is_made_one() {
        let words = |list: &[&str]| -> Vec<String> { list.iter().map(|&w| w.to_owned()).collect() };
        let names = words(&["menu::", "a_start"]);
        assert_eq!(either(&names), names);
        let own = "--filterset=test(/^(a|b)::/)";
        assert_eq!(either(&words(&[own])), [own]);
        assert_eq!(
            either(&words(&["menu::", own, "a(b),c"])),
            [
                "--filterset=test(~menu::)",
                own,
                "--filterset=test(~a(b\\)\\,c)"
            ]
        );
    }

    #[test]
    fn the_flags_are_read_and_a_wrong_one_refused() {
        let words = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        let read = flags(&words(&["abc", "e9t1-x", "--no-app", "--lane", "moves"])).expect("read");
        assert_eq!(read.app, Some(false));
        assert_eq!(read.lane, Some(Lane::Filters(vec!["moves".to_owned()])));
        let carry = ["abc", "e9t1-x", "--carried-from", "def", "a", "doc"];
        assert_eq!(
            flags(&words(&carry)).expect("read").carry,
            Some(("def".to_owned(), "a doc".to_owned()))
        );
        for wrong in [
            &["abc"][..],
            &["abc", "b", "--lane"],
            &["abc", "b", "--lane", "a b"],
            &["abc", "b", "--carried-from", "def"],
            &["abc", "b", "--app", "--carried-from", "def", "a doc"],
            &["abc", "b", "--fast"],
        ] {
            assert!(flags(&words(wrong)).is_none(), "{wrong:?}");
        }
    }
}
