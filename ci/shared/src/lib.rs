//! Shared CI: what each project's `xtask` runs (`cargo xtask <word>`), the
//! project's settings given by its own `xtask/src/main.rs`, this crate
//! pinned by `rev` in its `xtask/Cargo.toml` (README.md).

mod advisories;
mod app_for;
mod bundle;
mod carry;
mod categories;
mod check;
mod dev;
mod dist;
mod git;
mod glob;
mod gradle;
mod green;
mod hop;
mod icons;
mod lanes;
mod lock;
mod log;
mod main_again;
mod merge;
mod nextest;
mod notes;
mod opaque;
mod placeholder;
mod prepare;
mod probe;
mod push;
mod queue;
mod release;
mod rows;
mod run;
mod running;
mod scan;
mod screens;
mod settings;
mod shortcuts;
mod sign_in;
mod site;
mod split;
mod steps;
mod there;
mod turns;
mod units;
mod wait;
mod wasm;
mod watch;
mod watcher;
mod words;

pub use settings::{
    Admin, AppLane, Battery, Device, Forged, LanePorts, Lanes, Native, Prepare, Release, Scan,
    Screens, Scripts, Settings, SignIn, Site, Tauri, Units,
};

use std::{ffi::OsString, process::ExitCode};

/// The project's xtask: the word it was given, run with its settings.
/// Exits 0 green, 1 red or refused, 2 a wrong call or broken (a panic
/// too), 3 waiting for its lane note (`wait`, `green`), 124 out of time,
/// 130 stopped; `step` and `in-time` pass their
/// command's own code.
pub fn main(settings: Settings) -> ExitCode {
    std::panic::set_hook(Box::new(|info| {
        eprintln!("shared-ci: {info}");
        scan::left_behind();
        std::process::exit(2);
    }));
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match steps::watch_signals().and_then(|()| words::run(&settings, &args)) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("shared-ci: {error:#}");
            ExitCode::from(2)
        }
    }
}
