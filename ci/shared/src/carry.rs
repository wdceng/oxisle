//! A carry: a hash's verdict taken from an earlier hash's own green run,
//! where nothing changed since outside the carry paths, and no test and no
//! file a check reads (a script, the lint's) changed. The run checks a carry it is given; the watcher finds one itself. And a
//! deploy's words refuse edits not committed outside the carry paths.

use std::path::Path;

use anyhow::Result;

use crate::{
    Settings, check,
    git::{self, git},
    glob,
    notes::{self, Mark},
    run,
};

/// How far back the watcher looks for a green run to carry from.
const LOOK_BACK: &str = "20";

/// A carry refused: the run's exit code and why.
#[derive(Debug)]
pub struct Refused(pub u8, pub String);

/// `from` checked as the carry's source for `full`: marked green by a run
/// of its own, an ancestor, nothing changed since outside the carry paths,
/// no test and no file a check reads changed, onto a hash no run marked
/// red, a browser change's lane note (fetched already) run there. Its short
/// hash.
pub fn checked(
    root: &Path,
    settings: &Settings,
    from: &str,
    full: &str,
    hash: &str,
) -> Result<String, Refused> {
    let refused = |words: String| Refused(1, words);
    let carried = git(
        root,
        &[
            "rev-parse",
            "-q",
            "--verify",
            "--short=8",
            &format!("{from}^{{commit}}"),
        ],
    )
    .map_err(|_| Refused(2, format!("{from} is not in {}", root.display())))?;
    match Mark::of(&notes::verdict_of(root, &carried)) {
        Some(Mark::Green) => {}
        Some(Mark::Carried) => {
            return Err(refused(format!(
                "{carried} is itself carried: carry from the hash it names"
            )));
        }
        Some(Mark::Red | Mark::Waiting) | None => {
            return Err(refused(format!(
                "{carried} is not marked green: nothing to carry"
            )));
        }
    }
    if git(root, &["merge-base", "--is-ancestor", &carried, full]).is_err() {
        return Err(refused(format!(
            "{carried} is not an ancestor of {hash}: nothing to carry"
        )));
    }
    if Mark::of(&notes::verdict_of(root, full)) == Some(Mark::Red) {
        return Err(refused(format!(
            "{hash} is marked red: a carry never covers it"
        )));
    }
    carries(root, settings, &carried, full, hash).map_err(refused)?;
    // A browser change's own lane note: its tests ran at the source, or run now.
    if run::browser_changed(root, settings, full)
        && let Some(wanted) = notes::lane_filter(root, full)
        && !notes::filter_ran(&wanted, &notes::lines_of(root, &carried))
    {
        return Err(refused(format!(
            "{hash}'s lane note names {wanted}, which {carried} never ran"
        )));
    }
    Ok(carried)
}

/// Whether what changed from `carried` to `full` needs no run of its own:
/// the carry paths alone, no test and no file a check reads; else why not.
fn carries(
    root: &Path,
    settings: &Settings,
    carried: &str,
    full: &str,
    hash: &str,
) -> Result<(), String> {
    // Both sides of a rename: a file moved into docs/ leaves its old path.
    let changed = git(
        root,
        &["diff", "--no-renames", "--name-only", carried, full],
    )
    .map_err(|error| format!("{error:#}"))?;
    let outside: Vec<&str> = changed
        .lines()
        .filter(|path| !path.is_empty() && !glob::any(settings.carry_paths, path))
        .collect();
    if !outside.is_empty() {
        return Err(format!(
            "{hash} changes more than the carry paths since {carried}: {}",
            outside.join(" ")
        ));
    }
    // A changed test always runs again, whatever the settings carry.
    let tests: Vec<&str> = changed.lines().filter(|path| is_test(path)).collect();
    if !tests.is_empty() {
        return Err(format!(
            "{hash} changes tests since {carried}, never carried: {}",
            tests.join(" ")
        ));
    }
    // Nor a file a check reads, which the source's run never saw.
    let read: Vec<&str> = changed
        .lines()
        .filter(|path| !path.is_empty() && check::reads(root, settings, full, path))
        .collect();
    if !read.is_empty() {
        return Err(format!(
            "{hash} changes files the checks read since {carried}, never carried: {}",
            read.join(" ")
        ));
    }
    Ok(())
}

/// The first-parent ancestors of `full` a carry looks through, nearest first.
pub fn ancestors(root: &Path, full: &str) -> Vec<String> {
    git(
        root,
        &[
            "rev-list",
            "--first-parent",
            "--max-count",
            LOOK_BACK,
            &format!("{full}^"),
        ],
    )
    .map(|list| list.lines().map(str::to_owned).collect())
    .unwrap_or_default()
}

/// Whether `full`, not run yet, is a browser change that came with no lane
/// note at all (a plain `git push`) and no green run to carry from: held
/// till `push` names its test.
pub fn unnamed(root: &Path, settings: &Settings, full: &str, hash: &str) -> bool {
    !notes::lane_noted(root, full)
        && run::browser_changed(root, settings, full)
        && found(root, settings, full, hash).is_none()
}

/// The nearest ancestor of `full` whose lane note names a test, and that
/// test; the third whether `full` adds only what a carry covers since, so
/// the test is its own too.
pub fn named_before(
    root: &Path,
    settings: &Settings,
    full: &str,
) -> Option<(String, String, bool)> {
    ancestors(root, full).into_iter().find_map(|ancestor| {
        let filter = notes::lane_filter(root, &ancestor)?;
        let kept = carries(root, settings, &ancestor, full, full).is_ok();
        Some((ancestor, filter, kept))
    })
}

/// The watcher's carry for `full`: its nearest first-parent ancestor a run
/// of its own marked green, where the carry holds; `None` where none does,
/// or a red one comes first.
pub fn found(root: &Path, settings: &Settings, full: &str, hash: &str) -> Option<String> {
    for ancestor in &ancestors(root, full) {
        match Mark::of(&notes::verdict_of(root, ancestor)) {
            Some(Mark::Red) => return None,
            Some(Mark::Green) => return checked(root, settings, ancestor, full, hash).ok(),
            Some(Mark::Carried | Mark::Waiting) | None => {}
        }
    }
    None
}

/// Whether the checkout has edits not committed outside the carry paths,
/// code no run has tested: said, as the word `word`'s refusal.
pub fn edited(word: &str, root: &Path, settings: &Settings) -> Result<bool> {
    let mut files = git::uncommitted(root)?;
    files.retain(|path| !glob::any(settings.carry_paths, path));
    if files.is_empty() {
        return Ok(false);
    }
    eprintln!(
        "shared-ci {word}: edits not committed, which no run has tested: {}; commit them, or take them back",
        files.join(" ")
    );
    Ok(true)
}

/// Whether a path is a test's: under a `test` or `tests` folder.
fn is_test(path: &str) -> bool {
    path.split('/')
        .rev()
        .skip(1)
        .any(|folder| folder == "test" || folder == "tests")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_is_a_file_under_a_tests_folder() {
        for (path, said) in [
            ("tests/a.rs", true),
            ("e2e/tests/y.rs", true),
            ("src/test/x.rs", true),
            ("tests.md", false),
            ("docs/testing.md", false),
            ("tests", false),
        ] {
            assert_eq!(is_test(path), said, "{path}");
        }
    }
}
