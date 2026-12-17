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
    /// The browser lane `--lane` runs (`e2e/run.sh`'s).
    pub lane: Option<&'static str>,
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
    /// What `scan` scans and checks; `None` where the project has no scan.
    pub scan: Option<Scan>,
}

/// The site `scan` starts by the project's `security/site.sh` and scans,
/// and what it checks there besides the scanners' reports.
#[derive(Debug, Clone, Copy)]
pub struct Scan {
    /// The site's port, bound on 127.0.0.1.
    pub port: u16,
    /// The page that answers 200 once the site is up (`/up`).
    pub health: &'static str,
    /// The rate limits' variables the site is started with, raised past
    /// what the attacks send (`E2E_RATE_BURST`).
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
    /// The page that answers 200 signed in, where `security/sign-in.sh`
    /// signs ZAP in; `None` where ZAP scans signed out alone.
    pub signed_in: Option<&'static str>,
    /// Whether `security/probes.sh` adds checks of the project's own.
    pub probes: bool,
    /// The ZAP rules whose alert fails the scan whatever its risk.
    pub zap_fail: &'static [u32],
    /// The ZAP rules left out of the verdict and the list.
    pub zap_ignore: &'static [u32],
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
