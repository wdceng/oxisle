//! A carry: a hash's verdict taken from an earlier hash's own green run,
//! where nothing changed since outside the carry paths and no test changed.
//! The run checks a carry it is given; the watcher finds one itself.

use std::path::Path;

use crate::{Settings, git::git, glob, notes};

/// How far back the watcher looks for a green run to carry from.
const LOOK_BACK: &str = "20";

/// A carry refused: the run's exit code and why.
#[derive(Debug)]
pub struct Refused(pub u8, pub String);

/// `from` checked as the carry's source for `full`: marked green by a run
/// of its own, an ancestor, nothing changed since outside the carry paths,
/// no test changed, onto a hash no run marked red. Its short hash.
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
    let verdict = notes::verdict_of(root, &carried);
    if verdict.starts_with("green: carried ") {
        return Err(refused(format!(
            "{carried} is itself carried: carry from the hash it names"
        )));
    }
    if !verdict.starts_with("green:") {
        return Err(refused(format!(
            "{carried} is not marked green: nothing to carry"
        )));
    }
    if git(root, &["merge-base", "--is-ancestor", &carried, full]).is_err() {
        return Err(refused(format!(
            "{carried} is not an ancestor of {hash}: nothing to carry"
        )));
    }
    if notes::verdict_of(root, full).starts_with("red:") {
        return Err(refused(format!(
            "{hash} is marked red: a carry never covers it"
        )));
    }
    // Both sides of a rename: a file moved into docs/ leaves its old path.
    let changed = git(
        root,
        &["diff", "--no-renames", "--name-only", &carried, full],
    )
    .map_err(|error| refused(format!("{error:#}")))?;
    let outside: Vec<&str> = changed
        .lines()
        .filter(|path| !path.is_empty() && !glob::any(settings.carry_paths, path))
        .collect();
    if !outside.is_empty() {
        return Err(refused(format!(
            "{hash} changes more than the carry paths since {carried}: {}",
            outside.join(" ")
        )));
    }
    // A changed test always runs again, whatever the settings carry.
    let tests: Vec<&str> = changed.lines().filter(|path| is_test(path)).collect();
    if !tests.is_empty() {
        return Err(refused(format!(
            "{hash} changes tests since {carried}, never carried: {}",
            tests.join(" ")
        )));
    }
    Ok(carried)
}

/// The watcher's carry for `full`: its nearest first-parent ancestor a run
/// of its own marked green, where the carry holds; `None` where none does,
/// or a red one comes first.
pub fn found(root: &Path, settings: &Settings, full: &str, hash: &str) -> Option<String> {
    let ancestors = git(
        root,
        &[
            "rev-list",
            "--first-parent",
            "--max-count",
            LOOK_BACK,
            &format!("{full}^"),
        ],
    )
    .ok()?;
    for ancestor in ancestors.lines() {
        let verdict = notes::verdict_of(root, ancestor);
        if verdict.starts_with("red:") {
            return None;
        }
        if verdict.starts_with("green:") && !verdict.starts_with("green: carried ") {
            return checked(root, settings, ancestor, full, hash).ok();
        }
    }
    None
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
