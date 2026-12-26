//! `green [<rev>]`: before a deploy, whether the commit to deploy (HEAD by
//! default) is green, from the project's repo. The marks are fetched from
//! the run Mac's checkout; a merge's own commit with no mark reads the tip
//! it merged, only where their trees are the same. Prints the verdict and
//! exits as `wait` does (0 green, 1 red, 3 waiting); with no verdict at
//! all, the checks run instead (`check`), their exit its own, where it is
//! the commit checked out; any other commit is refused, exit 1. So is the
//! commit checked out with edits not committed outside the carry paths.

use std::{ffi::OsString, path::Path};

use anyhow::Result;

use crate::{Settings, carry, check, git, notes, wait, words};

const USAGE: &str = "usage: cargo xtask green [<rev>], from the project's repo";

/// The word `green`.
pub fn green(settings: &Settings, args: &[OsString]) -> Result<u8> {
    let rev = match words::texts(args).as_deref() {
        Some([_]) => "HEAD".to_owned(),
        Some([_, rev]) => (*rev).to_owned(),
        _ => {
            eprintln!("{USAGE}");
            return Ok(2);
        }
    };
    let root = match git::root_for("green") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    let Ok(full) = git::full_hash(&root, &rev) else {
        eprintln!("shared-ci green: {rev} is not a commit here");
        return Ok(2);
    };
    // A deploy builds the folder, not the commit.
    let checked_out = git::full_hash(&root, "HEAD")? == full;
    if checked_out && carry::edited("green", &root, settings)? {
        return Ok(1);
    }
    let runs = notes::runs(settings)?;
    if notes::fetched(&root, &runs).is_err() {
        eprintln!("shared-ci green: no marks fetched from {runs}, the ones here read");
    }
    let verdict = notes::verdict_of(&root, &tested(&root, &full));
    if verdict.is_empty() {
        let short = git::short(&root, &full)?;
        if !checked_out {
            eprintln!(
                "shared-ci green: {short}: no verdict, and it is not the commit checked out here, which the checks would look at"
            );
            return Ok(1);
        }
        println!("{short}: no verdict, the checks run instead");
        return check::check(settings, &[OsString::from("check")]);
    }
    println!("{verdict}");
    Ok(wait::code_of(&verdict))
}

/// The commit whose mark speaks for `full`: its own, else the tip it merged
/// where their trees are the same.
pub fn tested(root: &Path, full: &str) -> String {
    if notes::verdict_of(root, full).is_empty()
        && let Some(tip) = merged_tip(root, full)
    {
        return tip;
    }
    full.to_owned()
}

/// The tip a merge's own commit merged, where their trees are the same.
fn merged_tip(root: &Path, merge: &str) -> Option<String> {
    let tip = git::git(
        root,
        &["rev-parse", "-q", "--verify", &format!("{merge}^2")],
    )
    .ok()?;
    let tree = |rev: &str| git::git(root, &["rev-parse", &format!("{rev}^{{tree}}")]).ok();
    (tree(merge)? == tree(&tip)?).then_some(tip)
}
