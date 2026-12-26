//! Main tested again: two merges in a row leave main with files no run saw
//! together, so its own tip is run too: what changed since its last own
//! green run (`since`), and the browser tests its branches named since.

use std::{collections::BTreeSet, path::Path};

use crate::{
    Settings, carry,
    git::git,
    green,
    notes::{self, Mark},
};

/// The nearest main before `full` that is green, by its own mark or its
/// merged tip's; `None` where none is among the last ones.
pub fn last_green(root: &Path, full: &str) -> Option<String> {
    carry::ancestors(root, full).into_iter().find(|main| {
        Mark::of(&notes::verdict_of(root, &green::tested(root, main))).is_some_and(Mark::is_green)
    })
}

/// What main's own run at `full` reads its changes from: the last main a run
/// of its own marked green, never one green by its branch's run or carried,
/// which no run saw with the later ones; the oldest looked at where none is.
/// `None` for a main with none before it.
pub fn since(root: &Path, full: &str) -> Option<String> {
    let mut mains = carry::ancestors(root, full);
    let own = mains
        .iter()
        .position(|main| Mark::of(&notes::verdict_of(root, main)) == Some(Mark::Green));
    match own {
        Some(at) => Some(mains.swap_remove(at)),
        None => mains.pop(),
    }
}

/// The run `full` may be carried from: the one its last green main `base`
/// goes by, where only what a carry covers changed since.
pub fn carried(
    root: &Path,
    settings: &Settings,
    base: &str,
    full: &str,
    hash: &str,
) -> Option<String> {
    let tested = green::tested(root, base);
    let verdict = notes::verdict_of(root, &tested);
    let from = match Mark::of(&verdict)? {
        Mark::Green => tested,
        Mark::Carried => notes::carried_from(&verdict)?.to_owned(),
        Mark::Red | Mark::Waiting => return None,
    };
    carry::checked(root, settings, &from, full, hash).ok()
}

/// The tests the lane notes (fetched already) name on the commits main took
/// from `base` to `full`, sorted, once each, a name its commit's own run ran
/// green alone: any other may be no test's. `all` names none: a whole lane
/// is run on the maintainer's call alone.
pub fn filters(root: &Path, base: &str, full: &str) -> Vec<String> {
    let noted: BTreeSet<String> = notes::lanes_noted(root).into_iter().collect();
    let taken = git(root, &["rev-list", &format!("{base}..{full}")]).unwrap_or_default();
    let filters: BTreeSet<String> = taken
        .lines()
        .filter(|commit| noted.contains(*commit))
        .filter_map(|commit| {
            let filter = notes::lane_filter(root, commit)?;
            (filter != "all" && ran_green(root, commit, &filter)).then_some(filter)
        })
        .collect();
    filters.into_iter().collect()
}

/// Whether the commit's own run ran `filter` green.
fn ran_green(root: &Path, commit: &str, filter: &str) -> bool {
    let mut lines = notes::lines_of(root, commit);
    lines.retain(|line| notes::field(line, 7) == "green:");
    notes::filter_ran(filter, &lines)
}
