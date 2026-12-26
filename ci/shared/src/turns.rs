//! A Mac's turns: two, for every project's runs together, so no more than
//! two work on it at a time. A run takes one, a bar and the full run both,
//! each a lock in the user's caches, let go however its holder ends. What a
//! holder starts has its turn (`CI_TURN`) and waits for none; a lane started
//! by hand takes none.

use std::{env, fs::File, path::Path, process::Command};

use crate::{
    lanes, log,
    running::{self, Refused},
};

/// What the word that waits says first, which `queue` reads.
pub const WAITING: &str = "waiting for a turn";
/// The turns' folder, under the user's home; the tests' by its variable.
const FOLDER: &str = "Library/Caches/shared-ci/turns";
const FOLDER_VARIABLE: &str = "SHARED_CI_TURNS_DIR";
/// Each turn's lock.
const TURNS: [&str; 2] = ["1", "2"];
/// Set for what a holder starts.
const HELD: &str = "CI_TURN";

/// The turns held, till dropped.
#[derive(Debug)]
#[must_use = "a turn is held only while this is"]
pub struct Turns {
    _held: Vec<File>,
}

/// One turn taken for `user` of the repo `root`, waited for, said once, with
/// whose they are; `STOPPED` where a stop comes first.
pub fn one(root: &Path, user: &str) -> Result<Turns, String> {
    taken(root, user, |take| {
        waited(|| {
            let mut whose = Vec::new();
            for turn in TURNS {
                match take(turn) {
                    Err(Refused::Held(holder)) => whose.push(holder),
                    taken => return taken.map(|file| vec![file]),
                }
            }
            Err(Refused::Held(whose.join(", ")))
        })
    })
}

/// Both, as `one`: in one order, so two that want both never hold one each.
pub fn both(root: &Path, user: &str) -> Result<Turns, String> {
    taken(root, user, |take| {
        TURNS.iter().map(|turn| waited(|| take(turn))).collect()
    })
}

/// `command` given its starter's turns.
pub fn given(command: &mut Command) -> &mut Command {
    command.env(HELD, "1")
}

/// What `by` takes with each turn's lock; none where a starter holds them.
fn taken(
    root: &Path,
    user: &str,
    by: impl FnOnce(&dyn Fn(&str) -> Result<File, Refused>) -> Result<Vec<File>, String>,
) -> Result<Turns, String> {
    if env::var_os(HELD).is_some() {
        return Ok(Turns { _held: Vec::new() });
    }
    let folder = lanes::cache_folder(FOLDER, FOLDER_VARIABLE)?;
    let holder = lanes::holder(root, user);
    let take = |turn: &str| {
        running::take_in(&folder, "", turn, std::process::id(), &holder).map_err(|refused| {
            match refused {
                Refused::Held(said) => Refused::Held(lanes::whose(&said)),
                failed => failed,
            }
        })
    };
    by(&take).map(|held| Turns { _held: held })
}

/// `take` waited for, the wait's start and its end said.
fn waited<T>(take: impl FnMut() -> Result<T, Refused>) -> Result<T, String> {
    let mut had_to = false;
    let taken = running::wait_for("a turn", std::process::id(), take, |whose| {
        had_to = true;
        println!("{WAITING} on {} ({whose})", log::mac_of());
    })?;
    if had_to {
        println!("the turn taken");
    }
    Ok(taken)
}
