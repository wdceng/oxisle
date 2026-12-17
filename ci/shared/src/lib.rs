//! Shared CI: what each project's `xtask` runs (`cargo xtask <word>`), the
//! project's settings given by its own `xtask/src/main.rs`, this crate
//! pinned by `rev` in its `xtask/Cargo.toml` (README.md).

mod advisories;
mod check;
mod git;
mod glob;
mod hop;
mod lock;
mod log;
mod merge;
mod nextest;
mod notes;
mod prepare;
mod run;
mod scan;
mod settings;
mod steps;
mod watch;
mod words;

pub use settings::{Battery, Forged, Prepare, Scan, Settings};

use std::{ffi::OsString, process::ExitCode};

/// The project's xtask: the word it was given, run with its settings.
/// Exits 0 green, 1 red, 2 refused or broken (a panic too), 124 out of
/// time, 130 stopped; `step` and `in-time` pass their command's own code.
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
