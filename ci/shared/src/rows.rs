//! A branch merged into main, the task list (`docs/epics.md`) row by row:
//! two tasks that each add or change a row of their own never clash. The
//! merge itself is git's; the list is its merge driver's, this binary's
//! word `rows-merge`, named on git's command line alone (`merging`), so
//! `merge` and `queue` merge the same way and no repo is set up for it.
//!
//! A row is a table line whose first cell is a task's id (`E2t7`, `E2t7s3`).
//! One a side changed, moved to another table or removed takes that side;
//! new ones of both are kept, main's first; one both changed, or an id new
//! on both or twice on one, or written for a table's old columns, is refused
//! by name. The text around the rows is merged by git as any text, and the
//! whole list so where that is clean and the rows are not.

use std::{
    collections::{BTreeSet, HashMap},
    env,
    ffi::OsString,
    fs,
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
};

use anyhow::{Context, Result, bail};

use crate::{git::git, lock, log, steps};

/// The task list, in every project.
pub const LIST: &str = "docs/epics.md";
/// What stands in the text for a table's rows; no text has it.
const ROWS: char = '\u{1}';

/// Which side a merge is made on: git's own (`%A`), the other its `%B`.
#[derive(Debug, Clone, Copy)]
pub enum On {
    Main,
    Branch,
}

/// git's own options for a merge that takes the list row by row, before its
/// word: the driver, and the attribute that names it, in a file of `ci`.
pub fn merging(ci: &Path, on: On) -> Result<Vec<String>> {
    let attributes = ci.join("merge-attributes");
    let text = format!("{LIST} merge=rows\n");
    if fs::read_to_string(&attributes).ok().as_deref() != Some(&*text) {
        fs::create_dir_all(ci).with_context(|| format!("{} not made", ci.display()))?;
        // Whole or not at all: another merge may read it now.
        let partial = ci.join(format!(".merge-attributes.{}", std::process::id()));
        fs::write(&partial, &text)
            .and_then(|()| fs::rename(&partial, &attributes))
            .with_context(|| format!("{} not written", attributes.display()))?;
    }
    let binary = env::current_exe().context("this binary's path not read")?;
    let driver = log::quoted(&binary.to_string_lossy());
    let sides = match on {
        On::Main => "%A %B",
        On::Branch => "%B %A",
    };
    Ok([
        format!("core.attributesFile={}", attributes.display()),
        "merge.rows.name=the task list, row by row".to_owned(),
        format!("merge.rows.driver={driver} rows-merge %O {sides} %A"),
    ]
    .into_iter()
    .flat_map(|setting| ["-c".to_owned(), setting])
    .collect())
}

/// The files `tip` does not merge cleanly into `main` for, the list's with
/// its rows; `None` where it merges clean. No worktree, nothing written but
/// git's own objects.
pub fn clash(root: &Path, main: &str, tip: &str) -> Result<Option<String>> {
    let ci = lock::ci_dir(root);
    let merging = merging(&ci, On::Main)?;
    let repo = git(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    // In target/ci, where git leaves the driver's files meanwhile, never in
    // the project's folder; the attributes main's, not the folder's.
    let out = steps::command("git")
        .args(["--git-dir", &repo, "-c", "core.quotePath=false"])
        .arg(format!("--attr-source={main}"))
        .args(merging)
        .args(["merge-tree", "--write-tree", "--name-only", "--no-messages"])
        .args([main, tip])
        .current_dir(&ci)
        .output()
        .context("git did not start")?;
    let said = String::from_utf8_lossy(&out.stderr);
    match out.status.code() {
        Some(0) => Ok(None),
        Some(1) => {
            let rows = said_in(&said);
            // The merged tree's hash first, then the files.
            let text = String::from_utf8_lossy(&out.stdout);
            let files: Vec<String> = text
                .lines()
                .skip(1)
                .filter(|file| !file.is_empty())
                .map(|file| match rows {
                    Some(rows) if file == LIST => format!("{file} ({rows})"),
                    _ => file.to_owned(),
                })
                .collect();
            Ok(Some(files.join(", ")))
        }
        _ => bail!("git merge-tree: {}", said.trim()),
    }
}

/// The list's clash as the driver said it, in what git wrote: the last one,
/// after those of the commits both sides come from, merged first.
pub fn said_in(errors: &str) -> Option<&str> {
    let list = format!("{LIST}: ");
    errors
        .lines()
        .rev()
        .find_map(|line| Some(&line[line.find(&list)? + list.len()..]))
}

/// The word `rows-merge <base> <main> <branch> <into>`, as git calls a
/// merge driver: the list merged into `<into>`, 0; else why not, 1, which
/// git takes as a clash.
pub fn word(args: &[OsString]) -> Result<u8> {
    let [base, main, branch, into] = args else {
        eprintln!("usage: rows-merge <base> <main> <branch> <into>, called by git");
        return Ok(2);
    };
    let read = |path: &OsString| {
        fs::read_to_string(path).with_context(|| format!("{} not read", path.display()))
    };
    match merged(&read(base)?, &read(main)?, &read(branch)?) {
        Ok(text) => {
            fs::write(into, text).with_context(|| format!("{} not written", into.display()))?;
            Ok(0)
        }
        Err(why) => {
            eprintln!("{LIST}: {why}");
            // The clash left as git leaves any text's, for a person to solve.
            let (other, ours, theirs) = if into == main {
                (branch, "main", "the branch")
            } else {
                (main, "the branch", "main")
            };
            steps::command("git")
                .args(["merge-file", "-q", "-L", ours, "-L", "before", "-L", theirs])
                .args([into, base, other])
                .status()
                .context("git did not start")?;
            Ok(1)
        }
    }
}

/// A row: the table it stands in, and its line.
type Row<'a> = (String, &'a str);

/// One side's list, or their common one.
struct List<'a> {
    /// Its text, a line for each table's rows, named as the table.
    text: String,
    rows: HashMap<&'a str, Row<'a>>,
    /// Each table's ids, in their order.
    order: HashMap<String, Vec<&'a str>>,
    /// Each table's columns, where it has a header.
    columns: HashMap<String, usize>,
    /// How many tables stand under each heading.
    tables: HashMap<String, usize>,
}

impl<'a> List<'a> {
    fn read(text: &'a str, side: &str) -> Result<Self, String> {
        let mut list = Self {
            text: String::new(),
            rows: HashMap::new(),
            order: HashMap::new(),
            columns: HashMap::new(),
            tables: HashMap::new(),
        };
        // A table is named by the headings it stands under and its number
        // there: a heading like "Open" stands in many epics.
        let mut headings: Vec<&str> = Vec::new();
        let mut table = None;
        let tables = &mut list.tables;
        let mut opened = |headings: &[&str], text: &mut String| {
            let under = headings.join(" ");
            let number = tables.entry(under.clone()).or_default();
            *number += 1;
            let name = format!("{ROWS}{under} {number}");
            text.push_str(&name);
            text.push('\n');
            name
        };
        for line in text.lines() {
            if let Some(id) = id_of(line) {
                let at = table
                    .get_or_insert_with(|| opened(&headings, &mut list.text))
                    .clone();
                list.order.entry(at.clone()).or_default().push(id);
                if list.rows.insert(id, (at, line)).is_some() {
                    return Err(format!("{id} stands twice on {side}"));
                }
                continue;
            }
            let level = line.bytes().take_while(|byte| *byte == b'#').count();
            if level > 0 && line[level..].starts_with(' ') {
                headings.truncate(level - 1);
                headings.resize(level - 1, "");
                headings.push(line);
            }
            list.text.push_str(line);
            list.text.push('\n');
            // Open from its header on, so a table with no row has its place.
            table = is_header_end(line).then(|| {
                let name = opened(&headings, &mut list.text);
                let columns = line.split('|').filter(|cell| cell.contains('-')).count();
                list.columns.insert(name.clone(), columns);
                name
            });
        }
        Ok(list)
    }

    fn order(&self, table: &str) -> &[&'a str] {
        self.order.get(table).map_or(&[], Vec::as_slice)
    }
}

/// The task's id a table line opens with.
fn id_of(line: &str) -> Option<&str> {
    let (id, _) = line.strip_prefix('|')?.split_once('|')?;
    let id = id.trim();
    let number = |text: &str, after: char| {
        let rest = text.strip_prefix(after)?;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        (digits > 0).then(|| rest[digits..].to_owned())
    };
    let rest = number(&number(id, 'E')?, 't')?;
    (rest.is_empty() || number(&rest, 's').is_some_and(|rest| rest.is_empty())).then_some(id)
}

/// Whether a line is the one under a table's header (`|---|:--|`).
fn is_header_end(line: &str) -> bool {
    line.starts_with('|') && line.contains("--") && line.chars().all(|c| "|-: ".contains(c))
}

/// Main's list (`ours`) and the branch's (`theirs`) as one; else the rows
/// or the text that clash. What the rows refuse is taken as git merges any
/// text, where that is clean (a heading renamed, a base that is itself a
/// clash).
fn merged(base: &str, ours: &str, theirs: &str) -> Result<String, String> {
    let sides = [List::read(ours, "main")?, List::read(theirs, "the branch")?];
    let whole = |text: String| checked(&text, &sides).map(|()| text);
    by_rows(base, &sides).and_then(whole).or_else(|why| {
        merged_text(base, ours, theirs)
            .and_then(whole)
            .map_err(|_| why)
    })
}

/// A merged list looked over: no id twice in it, and each row in a table of
/// as many columns as its own side wrote it for.
fn checked(text: &str, sides: &[List; 2]) -> Result<(), String> {
    let merged = List::read(text, "the two together")?;
    let columns = |list: &List, table: &str| list.columns.get(table).copied();
    let mut old: Vec<&str> = merged
        .rows
        .iter()
        .filter(|(id, (table, line))| {
            !sides.iter().any(|side| {
                side.rows.get(*id).is_some_and(|(at, said)| {
                    said == line && columns(side, at) == columns(&merged, table)
                })
            })
        })
        .map(|(id, _)| *id)
        .collect();
    old.sort_unstable();
    if old.is_empty() {
        Ok(())
    } else {
        Err(format!("{} written for other columns", old.join(", ")))
    }
}

/// `merged` by the rows' ids.
fn by_rows(base: &str, [ours, theirs]: &[List; 2]) -> Result<String, String> {
    let base = &List::read(base, "the commit both come from")?;
    // Tables under one heading are told apart by their number alone, which
    // text moved around them can change.
    let lists = [base, ours, theirs];
    if lists.iter().any(|list| list.text != base.text)
        && let Some((heading, _)) = lists
            .iter()
            .flat_map(|list| &list.tables)
            .find(|(_, tables)| **tables > 1)
    {
        return Err(format!("the tables under {heading} may not be the same"));
    }

    let ids: BTreeSet<&str> = lists
        .iter()
        .flat_map(|list| list.rows.keys().copied())
        .collect();
    let mut rows: HashMap<&str, &Row> = HashMap::new();
    let mut clashing = Vec::new();
    for id in ids {
        let [was, here, there] = lists.map(|list| list.rows.get(id));
        let kept = if here == there || there == was {
            here
        } else if here == was {
            there
        } else {
            clashing.push(if was.is_none() {
                format!("{id} new on both sides")
            } else {
                format!("{id} changed on both sides")
            });
            continue;
        };
        if let Some(row) = kept {
            rows.insert(id, row);
        }
    }
    if !clashing.is_empty() {
        return Err(clashing.join(", "));
    }

    let mut left: BTreeSet<&str> = rows.keys().copied().collect();
    let mut text = String::new();
    for line in merged_text(&base.text, &ours.text, &theirs.text)?.lines() {
        if !line.starts_with(ROWS) {
            text.push_str(line);
            text.push('\n');
            continue;
        }
        let orders = lists.map(|list| list.order(line));
        let stays = |id: &str| rows.get(id).is_some_and(|(table, _)| table == line);
        for id in in_order(orders, stays)? {
            // A table's name found twice in the merged text gives a row once.
            if left.remove(id)
                && let Some((_, row)) = rows.get(id)
            {
                text.push_str(row);
                text.push('\n');
            }
        }
    }
    if !left.is_empty() {
        let left: Vec<&str> = left.into_iter().collect();
        return Err(format!("the table of {} is gone", left.join(", ")));
    }
    Ok(text)
}

/// A table's rows that stay in it, in main's order, the branch's own put
/// after the row they follow there and after main's new ones; in the
/// branch's order where it alone moved rows about.
fn in_order<'a>(
    [base, ours, theirs]: [&[&'a str]; 3],
    stays: impl Fn(&str) -> bool,
) -> Result<Vec<&'a str>, String> {
    let shared = |list: &[&'a str]| -> Vec<&'a str> {
        let all = |id: &&str| [base, ours, theirs].iter().all(|list| list.contains(id));
        list.iter().copied().filter(all).collect()
    };
    let (was, here, there) = (shared(base), shared(ours), shared(theirs));
    let (first, second) = if there == was || here == there {
        (ours, theirs)
    } else if here == was {
        (theirs, ours)
    } else {
        return Err(format!("the order from {} on both sides", was.join(", ")));
    };
    let mut list: Vec<&str> = first.iter().copied().filter(|id| stays(id)).collect();
    for (at, id) in second.iter().enumerate() {
        if !stays(id) || list.contains(id) {
            continue;
        }
        let mut place = second[..at]
            .iter()
            .rev()
            .find_map(|before| list.iter().position(|id| id == before))
            .map_or(0, |before| before + 1);
        while list
            .get(place)
            .is_some_and(|next| !base.contains(next) && !second.contains(next))
        {
            place += 1;
        }
        list.insert(place, id);
    }
    Ok(list)
}

/// The text around the rows, merged by git's own `merge-file`.
fn merged_text(base: &str, ours: &str, theirs: &str) -> Result<String, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let at = env::temp_dir().join(format!("shared-ci-rows-{}-{number}", std::process::id()));
    let merged = merged_in(&at, [("ours", ours), ("base", base), ("theirs", theirs)]);
    let _ = fs::remove_dir_all(&at);
    match merged {
        Ok(Some(text)) => Ok(text),
        Ok(None) => Err("its text around the rows changed on both sides".to_owned()),
        Err(error) => Err(format!("not merged: {error:#}")),
    }
}

/// The three texts merged in the folder `at`; `None` where they clash.
fn merged_in(at: &Path, texts: [(&str, &str); 3]) -> Result<Option<String>> {
    fs::create_dir_all(at)?;
    for (name, text) in texts {
        fs::write(at.join(name), text)?;
    }
    let out = steps::command("git")
        .args(["merge-file", "-p", "ours", "base", "theirs"])
        .current_dir(at)
        .output()?;
    match out.status.code() {
        Some(0) => Ok(Some(String::from_utf8_lossy(&out.stdout).into_owned())),
        // How many clashes, 127 at most; more is an error.
        Some(1..=127) => Ok(None),
        _ => bail!("{}", String::from_utf8_lossy(&out.stderr).trim()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "# Epics\n\n| Epic | Name |\n|---|---|\n| E1 | One |\n\n## E1: one\n\n### Open\n\n| Task | Stage |\n|---|---|\n| E1t1 | Open |\n| E1t2 | Open |\n\n### Merged\n\n| Task | Stage |\n|---|---|\n| E1t0 | Merged |\n\n## E2: two\n\n### Open\n\n| Task | Stage |\n|---|---|\n\nThe end.\n";

    /// `BASE` with each text replaced by the other.
    fn with(changes: &[(&str, &str)]) -> String {
        changes.iter().fold(BASE.to_owned(), |text, (from, to)| {
            assert!(text.contains(from), "no {from}");
            text.replacen(from, to, 1)
        })
    }

    #[test]
    fn a_row_is_a_tasks_by_its_first_cell() {
        for (line, id) in [
            ("| E2t7 | words |", Some("E2t7")),
            ("| E2t17s3 | E1t1 |", Some("E2t17s3")),
            ("|E2t7|", Some("E2t7")),
            ("| E2 | an epic |", None),
            ("| E2t7x | words |", None),
            ("| E2t7s | words |", None),
            ("| Task | What |", None),
            ("E2t7 | words |", None),
            ("| E2t7", None),
        ] {
            assert_eq!(id_of(line), id, "{line}");
        }
    }

    /// Two tasks, each its own new row at one place and one marking a row
    /// before it: every row kept, main's first.
    #[test]
    fn rows_of_two_tasks_are_both_kept() {
        let ours = with(&[(
            "| E1t2 | Open |\n",
            "| E1t2 | Merged |\n| E1t3 | Testing |\n| E1t4 | Testing |\n",
        )]);
        let theirs = with(&[(
            "| E1t1 | Open |\n| E1t2 | Open |\n",
            "| E1t1 | Dropped |\n| E1t2 | Open |\n| E1t5 | Testing |\n| E1t5s2 | Testing |\n",
        )]);
        let both = with(&[(
            "| E1t1 | Open |\n| E1t2 | Open |\n",
            "| E1t1 | Dropped |\n| E1t2 | Merged |\n| E1t3 | Testing |\n| E1t4 | Testing |\n| E1t5 | Testing |\n| E1t5s2 | Testing |\n",
        )]);
        assert_eq!(merged(BASE, &ours, &theirs), Ok(both));
        assert_eq!(merged(BASE, BASE, &theirs), Ok(theirs.clone()));
        assert_eq!(merged(BASE, &ours, BASE), Ok(ours));
    }

    /// Rows moved to another table by both sides, one each, the first rows
    /// of an empty table, and the text around them changed by one.
    #[test]
    fn rows_move_between_tables_and_fill_an_empty_one() {
        let ours = with(&[
            ("| E1t1 | Open |\n", ""),
            (
                "| E1t0 | Merged |\n",
                "| E1t1 | Merged |\n| E1t0 | Merged |\n",
            ),
            ("\nThe end.", "| E2t1 | Open |\n\nThe end."),
        ]);
        let theirs = with(&[
            ("| E1t2 | Open |\n", ""),
            (
                "| E1t0 | Merged |\n",
                "| E1t2 | Merged |\n| E1t0 | Merged |\n",
            ),
            ("\nThe end.", "| E2t2 | Open |\n\nThe very end."),
        ]);
        let both = with(&[
            ("| E1t1 | Open |\n| E1t2 | Open |\n", ""),
            (
                "| E1t0 | Merged |\n",
                "| E1t1 | Merged |\n| E1t2 | Merged |\n| E1t0 | Merged |\n",
            ),
            (
                "\nThe end.",
                "| E2t1 | Open |\n| E2t2 | Open |\n\nThe very end.",
            ),
        ]);
        assert_eq!(merged(BASE, &ours, &theirs), Ok(both));
    }

    #[test]
    fn a_branch_that_sorts_its_table_keeps_its_order() {
        let sorted = with(&[(
            "| E1t1 | Open |\n| E1t2 | Open |\n",
            "| E1t2 | Open |\n| E1t1 | Open |\n",
        )]);
        let ours = with(&[("| E1t2 | Open |\n", "| E1t2 | Open |\n| E1t3 | Open |\n")]);
        let both = with(&[(
            "| E1t1 | Open |\n| E1t2 | Open |\n",
            "| E1t2 | Open |\n| E1t3 | Open |\n| E1t1 | Open |\n",
        )]);
        assert_eq!(merged(BASE, &ours, &sorted), Ok(both));
    }

    #[test]
    fn what_both_sides_changed_is_refused_by_name() {
        let refused = |ours: &str, theirs: &str| merged(BASE, ours, theirs).expect_err("a clash");
        let row = |text: &str| with(&[("| E1t2 | Open |\n", text)]);
        assert_eq!(
            refused(&row("| E1t2 | Merged |\n"), &row("| E1t2 | Dropped |\n")),
            "E1t2 changed on both sides"
        );
        assert_eq!(
            refused(&row(""), &row("| E1t2 | Dropped |\n")),
            "E1t2 changed on both sides"
        );
        assert_eq!(
            refused(
                &row("| E1t2 | Open |\n| E1t3 | One job |\n"),
                &row("| E1t2 | Open |\n| E1t3 | Another |\n")
            ),
            "E1t3 new on both sides"
        );
        assert_eq!(
            refused(&row("| E1t2 | Open |\n| E1t1 | Again |\n"), BASE),
            "E1t1 stands twice on main"
        );
        assert_eq!(
            refused(
                &with(&[("The end.", "One end.")]),
                &with(&[("The end.", "Another end.")])
            ),
            "its text around the rows changed on both sides"
        );
        let gone = with(&[(
            "## E2: two\n\n### Open\n\n| Task | Stage |\n|---|---|\n\n",
            "",
        )]);
        let filled = with(&[("\nThe end.", "| E2t1 | Open |\n\nThe end.")]);
        assert_eq!(refused(&gone, &filled), "the table of E2t1 is gone");
        // New columns on main, a row of the old ones on the branch.
        let wider = with(&[(
            "| Task | Stage |\n|---|---|\n| E1t1 | Open |\n| E1t2 | Open |\n",
            "| Task | Stage | Who |\n|---|---|---|\n| E1t1 | Open | - |\n| E1t2 | Open | - |\n",
        )]);
        assert_eq!(
            refused(&wider, &row("| E1t2 | Open |\n| E1t3 | words |\n")),
            "E1t3 written for other columns"
        );
    }

    /// A heading renamed on one side, a base that is itself a clash, a table
    /// put above another under one heading: as git merges any text.
    #[test]
    fn what_the_rows_refuse_is_taken_where_git_merges_it_clean() {
        let renamed = with(&[("## E1: one", "## E1: another")]);
        let changed = with(&[("| E1t2 | Open |\n", "| E1t2 | Merged |\n| E1t3 | Open |\n")]);
        let both = changed.replacen("## E1: one", "## E1: another", 1);
        assert_eq!(merged(BASE, &renamed, &changed), Ok(both));

        let clash = with(&[(
            "| E1t1 | Open |\n",
            "<<<<<<< a\n| E1t1 | One |\n=======\n| E1t1 | Two |\n>>>>>>> b\n",
        )]);
        let solved = with(&[("| E1t1 | Open |\n", "| E1t1 | Both |\n")]);
        let more = solved.replacen("The end.", "The very end.", 1);
        assert_eq!(merged(&clash, &solved, &more), Ok(more));

        let above = with(&[(
            "### Open\n\n| Task | Stage |\n|---|---|\n| E1t1",
            "### Open\n\nFirst:\n\n| Task | Stage |\n|---|---|\n| E1t9 | Open |\n\nThen:\n\n| Task | Stage |\n|---|---|\n| E1t1",
        )]);
        let added = with(&[("| E1t2 | Open |\n", "| E1t2 | Open |\n| E1t3 | Open |\n")]);
        let both = above.replacen("| E1t2 | Open |\n", "| E1t2 | Open |\n| E1t3 | Open |\n", 1);
        assert_eq!(merged(BASE, &added, &above), Ok(both.clone()));
        // The first of the two gone, a row added to it: refused.
        let gone = above.replacen(
            "First:\n\n| Task | Stage |\n|---|---|\n| E1t9 | Open |\n\n",
            "",
            1,
        );
        let filled = above.replacen("| E1t9 | Open |\n", "| E1t9 | Open |\n| E1t5 | Open |\n", 1);
        let said = merged(&above, &gone, &filled).expect_err("a clash");
        assert!(
            said.starts_with("the tables under ") && said.ends_with(" may not be the same"),
            "{said}"
        );
    }

    /// The commits both sides come from are merged first: the last word is
    /// the merge's own.
    #[test]
    fn a_clash_is_the_last_one_said() {
        let said = "docs/epics.md: E1t1 changed on both sides\na line\nerror: docs/epics.md: E1t2 new on both sides\n";
        assert_eq!(said_in(said), Some("E1t2 new on both sides"));
        assert_eq!(said_in("CONFLICT (content)"), None);
    }
}
