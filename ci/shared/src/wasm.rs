//! The browser half's own tests: the settings' `wasm_tests` crates built
//! for wasm32 and run by `wasm-bindgen-test-runner` at the lock's
//! wasm-bindgen, in headless Chrome by its chromedriver. The runner is
//! `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER` where set, else
//! cargo-leptos's download of that version, else shared CI's own, fetched
//! once from wasm-bindgen's release.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
};

use crate::{Settings, lanes, steps};

/// The variable cargo reads the wasm32 test runner from.
pub const RUNNER: &str = "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER";

/// The Macs' build of wasm-bindgen's tools.
const ARCH: &str = "aarch64-apple-darwin";

/// cargo's words for the tests: each crate's library, for wasm32, the
/// browser half's features alone where it has them.
pub fn args(settings: &Settings) -> Vec<String> {
    let mut args = vec!["test".to_owned()];
    for package in settings.wasm_tests {
        args.extend(["-p".to_owned(), (*package).to_owned()]);
    }
    args.extend(["--lib", "--target", "wasm32-unknown-unknown"].map(str::to_owned));
    if let Some(features) = settings.wasm_features {
        args.extend(["--no-default-features", "--features", features].map(str::to_owned));
    }
    args
}

/// The test runner for the project at `root`, or why there is none.
pub fn runner(root: &Path) -> Result<PathBuf, String> {
    if let Some(given) = std::env::var_os(RUNNER).filter(|path| !path.is_empty()) {
        return Ok(PathBuf::from(given));
    }
    let lock = fs::read_to_string(root.join("Cargo.lock"))
        .map_err(|error| format!("Cargo.lock: {error}"))?;
    let version = locked_version(&lock).ok_or("no wasm-bindgen in Cargo.lock")?;
    let unpacked = format!("wasm-bindgen-{version}-{ARCH}/wasm-bindgen-test-runner");
    let leptos = lanes::caches(&format!(
        "cargo-leptos/wasm-bindgen-{version}/wasm-bindgen-{version}/{unpacked}"
    ));
    if lanes::executable(&leptos) {
        return Ok(leptos);
    }
    let own = lanes::caches(&format!("shared-ci/wasm-bindgen-{version}"));
    let runner = own.join(&unpacked);
    if !lanes::executable(&runner) {
        fetch(version, &own)?;
    }
    if lanes::executable(&runner) {
        Ok(runner)
    } else {
        Err(format!("{} not in the release", runner.display()))
    }
}

/// wasm-bindgen's release for the Macs, unpacked into `into`.
fn fetch(version: &str, into: &Path) -> Result<(), String> {
    fs::create_dir_all(into).map_err(|error| format!("{}: {error}", into.display()))?;
    let url = format!(
        "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/{version}/wasm-bindgen-{version}-{ARCH}.tar.gz"
    );
    let archive = into.join(format!("download-{}.tar.gz", std::process::id()));
    let unpacked = lanes::fetched(&url, &archive).and_then(|()| {
        let mut tar = steps::command("tar");
        tar.arg("-xzf")
            .arg(&archive)
            .arg("-C")
            .arg(into)
            .stdin(Stdio::null());
        match steps::run(&mut tar, None) {
            Ok(steps::Outcome::Exited(status)) if status.success() => Ok(()),
            Ok(outcome) => Err(format!("{url}: not unpacked ({})", outcome.code())),
            Err(error) => Err(format!("{url}: not unpacked: {error:#}")),
        }
    });
    let _ = fs::remove_file(&archive);
    unpacked
}

/// The wasm-bindgen version a lock holds.
fn locked_version(lock: &str) -> Option<&str> {
    let mut lines = lock.lines();
    while let Some(line) = lines.next() {
        if line == "name = \"wasm-bindgen\"" {
            return lines
                .next()?
                .strip_prefix("version = \"")?
                .strip_suffix('"');
        }
    }
    None
}

/// The tests passed and failed, summed over every crate's `test result:`
/// line; `None` where no crate's tests ran to their summary.
pub fn counts(output: &str) -> Option<(u32, u32)> {
    let mut summed = None;
    for line in output.lines() {
        let Some(rest) = line.trim().strip_prefix("test result: ") else {
            continue;
        };
        // "FAILED. 1 passed; 1 failed; …": each part's last word its label.
        let number = |word: &str| {
            rest.split("; ").find_map(|part| {
                let (before, label) = part.rsplit_once(' ')?;
                if label == word {
                    before.rsplit(' ').next()?.parse::<u32>().ok()
                } else {
                    None
                }
            })
        };
        let (passed, failed) = (number("passed")?, number("failed")?);
        let (all_passed, all_failed) = summed.unwrap_or((0, 0));
        summed = Some((all_passed + passed, all_failed + failed));
    }
    summed
}

/// The failed tests' names, as libtest says them (`test a::b ... FAIL`).
pub fn failed_names(output: &str) -> String {
    let mut names: Vec<&str> = output
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("test ")?;
            let (name, verdict) = rest.split_once(" ... ")?;
            verdict.starts_with("FAIL").then_some(name)
        })
        .collect();
    names.sort_unstable();
    names.dedup();
    names.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_locks_wasm_bindgen_is_read_and_its_neighbours_are_not() {
        let lock = "[[package]]\nname = \"wasm-bindgen-futures\"\nversion = \"0.4.50\"\n\n[[package]]\nname = \"wasm-bindgen\"\nversion = \"0.2.130\"\n";
        assert_eq!(locked_version(lock), Some("0.2.130"));
        assert_eq!(locked_version("[[package]]\nname = \"serde\"\n"), None);
    }

    #[test]
    fn each_crates_summary_is_summed_and_a_failure_named() {
        let output = "running 2 tests\ntest a::one ... ok\ntest a::two ... FAIL\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored; 0 filtered out; finished in 0.20s\n\ntest result: ok. 5 passed; 0 failed; 0 ignored; 0 filtered out; finished in 1.00s\n";
        assert_eq!(counts(output), Some((6, 1)));
        assert_eq!(failed_names(output), "a::two");
        assert_eq!(counts("error: could not compile `site-ui`\n"), None);
    }
}
