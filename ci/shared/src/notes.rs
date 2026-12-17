//! A hash's mark (`git notes --ref=ci`): its verdict, a blank line, then
//! the run lines that gave it; and its lane note (`--ref=ci-lane`), the
//! filter its browser change's tests go by.

use std::{io::Write, path::Path, process::Stdio};

use anyhow::{Context, Result, bail};

use crate::{git::git, steps};

/// The red line of a browser change run with no lane note: the run writes
/// it, the watcher reads it.
pub const LANE_NOT_RUN: &str = "a browser change, its lane not run";

/// A hash's verdict, the first line of its mark; empty where it has none.
pub fn verdict_of(root: &Path, hash: &str) -> String {
    note(root, "ci", hash)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// The run lines of a hash's mark.
pub fn lines_of(root: &Path, hash: &str) -> Vec<String> {
    note(root, "ci", hash)
        .split_once("\n\n")
        .map(|(_, lines)| lines.lines().map(str::to_owned).collect())
        .unwrap_or_default()
}

/// The filter a hash's lane note names, fetched from origin first; `None`
/// where it has none, or it says `none`.
pub fn lane_note(root: &Path, hash: &str) -> Option<String> {
    // A fetch that fails leaves the notes this checkout has.
    git(
        root,
        &[
            "fetch",
            "-q",
            "origin",
            "+refs/notes/ci-lane:refs/notes/ci-lane",
        ],
    )
    .ok();
    let filter = note(root, "ci-lane", hash)
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned();
    (!filter.is_empty() && filter != "none").then_some(filter)
}

/// Whether a hash red for its lane not run alone has a lane note now, one
/// that names tests (fetched already).
pub fn lane_note_came(root: &Path, hash: &str) -> bool {
    let filter = lane_filter(root, hash);
    if filter.trim().is_empty() || filter.trim() == "none" {
        return false;
    }
    let gone = format!(" red: {LANE_NOT_RUN}");
    let reds: Vec<String> = lines_of(root, hash)
        .into_iter()
        .filter(|line| field(line, 7) == "red:")
        .collect();
    !reds.is_empty() && reds.iter().all(|line| line.contains(&gone))
}

/// The filter of a hash's lane note as it is here, its first line; empty
/// where it has none.
pub fn lane_filter(root: &Path, hash: &str) -> String {
    note(root, "ci-lane", hash)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// A note's text; empty where there is none.
fn note(root: &Path, kind: &str, hash: &str) -> String {
    git(root, &["notes", &format!("--ref={kind}"), "show", hash]).unwrap_or_default()
}

/// The verdict marked on the hash: `<verdict>: <what>`, a blank line, the lines.
pub fn mark(root: &Path, hash: &str, verdict: &str, lines: &[String]) -> Result<()> {
    let mut adding = steps::command("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "user.name=ci/run",
            "-c",
            "user.email=ci@localhost",
            "notes",
            "--ref=ci",
            "add",
            "-f",
            "-F",
            "-",
            hash,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("git did not start")?;
    let text = format!("{verdict}\n\n{}\n", lines.join("\n"));
    adding
        .stdin
        .take()
        .context("git took no input")?
        .write_all(text.as_bytes())
        .context("git took no input")?;
    if !adding.wait().context("git not waited for")?.success() {
        bail!("the verdict not marked on {hash}");
    }
    Ok(())
}

/// A line's words: `<date> <time> <hash> <branch> <run> <mac> <verdict>: …`.
pub fn field(line: &str, at: usize) -> &str {
    line.split_whitespace().nth(at - 1).unwrap_or_default()
}

/// The filter a run line names (`; filter <word>`); empty where none.
pub fn filter_of(line: &str) -> &str {
    line.find("; filter ")
        .map(|at| &line[at + 9..])
        .map(|rest| {
            let end = rest.find([' ', ';']).unwrap_or(rest.len());
            &rest[..end]
        })
        .unwrap_or_default()
}

/// A mark's run lines, an earlier run's first, each run kept by its part
/// and its filter: a later line of the same part and filter takes the
/// earlier one's place, another filter's stays; in the order each part and
/// filter first ran.
pub fn latest(lines: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut kept: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let key = format!("{} {}", field(&line, 5), filter_of(&line));
        match kept.iter_mut().find(|(at, _)| *at == key) {
            Some((_, text)) => *text = line,
            None => kept.push((key, line)),
        }
    }
    kept.into_iter().map(|(_, line)| line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rerun_of_a_part_and_filter_takes_its_place() {
        let lines = [
            "d t h b suite M5 green: 1 passed",
            "d t h b firefox M5 red: 0 passed; filter moves (out)",
            "d t h b firefox M5 green: 2 passed; filter other",
            "",
            "d t h b firefox M5 green: 3 passed; filter moves",
        ]
        .map(str::to_owned);
        assert_eq!(
            latest(lines),
            [
                "d t h b suite M5 green: 1 passed",
                "d t h b firefox M5 green: 3 passed; filter moves",
                "d t h b firefox M5 green: 2 passed; filter other",
            ]
        );
        assert_eq!(filter_of("a; filter moves (x)"), "moves");
        assert_eq!(filter_of("a; filter moves; b"), "moves");
        assert_eq!(filter_of("no filter here"), "");
    }
}
