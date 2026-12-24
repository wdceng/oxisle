//! `wait <hash>`: a hash's run waited for, from the project's repo: its
//! mark fetched from the run Mac's checkout every 20 seconds until it has
//! one; then its verdict and its lines printed. Exits 0 green, 1 red, 3
//! waiting for its lane note, 124 with no mark after two hours, 2 on a
//! wrong call, 130 stopped.

use std::{
    ffi::OsString,
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;

use crate::{
    Settings, git,
    notes::{self, Mark},
    steps, words,
};

const USAGE: &str = "usage: cargo xtask wait <hash>, from the project's repo";

/// How often the marks are fetched again.
const EVERY: Duration = Duration::from_secs(20);
/// How long a run is waited for.
const LIMIT: Duration = Duration::from_secs(2 * 60 * 60);

/// The word `wait`.
pub fn wait(settings: &Settings, args: &[OsString]) -> Result<u8> {
    let Some(&[_, hash]) = words::texts(args).as_deref() else {
        eprintln!("{USAGE}");
        return Ok(2);
    };
    let root = match git::root_for("wait") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    let Ok(full) = git::full_hash(&root, hash) else {
        eprintln!("shared-ci wait: {hash} is not a commit here");
        return Ok(2);
    };
    let short = git::short(&root, &full)?;
    let runs = notes::runs(settings)?;
    let end = Instant::now() + LIMIT;
    let mut said = false;
    loop {
        if notes::fetched(&root, &runs).is_err() {
            eprintln!("shared-ci wait: no marks fetched from {runs}, trying again");
        }
        let verdict = notes::verdict_of(&root, &full);
        if !verdict.is_empty() {
            println!("{short} {verdict}");
            for line in notes::lines_of(&root, &full) {
                println!("  {line}");
            }
            return Ok(code_of(&verdict));
        }
        if !said {
            println!("{short}: no verdict yet, waiting");
            said = true;
        }
        if Instant::now() > end {
            eprintln!("shared-ci wait: {short} still has no verdict after two hours");
            return Ok(124);
        }
        // Stopped mid-wait, the word ends at once.
        let slept = Instant::now() + EVERY;
        while Instant::now() < slept {
            if steps::stopped() {
                return Ok(130);
            }
            thread::sleep(Duration::from_millis(200));
        }
    }
}

/// A verdict's exit: 0 green, 3 waiting, 1 anything else.
pub(crate) fn code_of(verdict: &str) -> u8 {
    match Mark::of(verdict) {
        Some(Mark::Green | Mark::Carried) => 0,
        Some(Mark::Waiting) => 3,
        Some(Mark::Red) | None => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verdict_is_its_exit() {
        assert_eq!(code_of("green: suite, advisories"), 0);
        assert_eq!(code_of("green: carried from abc, docs"), 0);
        assert_eq!(
            code_of("waiting: suite; the lane note's filter x not run"),
            3
        );
        assert_eq!(code_of("red: suite"), 1);
    }
}
