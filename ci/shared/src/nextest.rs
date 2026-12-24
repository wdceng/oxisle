//! nextest's output read: its summary's counts, the tests it names as
//! failed, and a browser lane's `== <lane>:` lines judged.

use std::{collections::BTreeSet, fs, path::Path};

use crate::log::Verdict;

/// A summary's counts: the passed without the flaky, the flaky (passed on
/// a retry), the failed (timed out, not started, never run too).
#[derive(Debug, PartialEq, Eq)]
pub struct Counts {
    pub passed: i64,
    pub flaky: i64,
    pub failed: i64,
}

/// A file's text, any bytes read; empty where it cannot be read.
pub fn read(path: &Path) -> String {
    text_of(path).unwrap_or_default()
}

/// A file's text, a byte that is no text replaced; `None` where it cannot
/// be read.
pub fn text_of(path: &Path) -> Option<String> {
    fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether a line is a summary's (`     Summary [`).
pub(crate) fn is_summary(line: &str) -> bool {
    line.trim_start_matches(' ').starts_with("Summary [")
}

/// The last summary's counts in nextest's output; `None` where there is
/// none. A run cut short ("12/40 tests run") counts the tests it never ran
/// as failed, so it is never read green.
pub fn counts(output: &str) -> Option<Counts> {
    let line = output.lines().rev().find(|line| is_summary(line))?;
    let words: Vec<&str> = line
        .split_whitespace()
        .map(|word| word.trim_matches(|c| matches!(c, ',' | ';' | ':' | '(' | ')')))
        .collect();
    let (mut passed, mut flaky, mut failed) = (0, 0, 0);
    for (at, word) in words.iter().enumerate() {
        let next = |step: usize| words.get(at + step).copied().unwrap_or_default();
        if let Some((ran, of)) = word.split_once('/')
            && let (Ok(ran), Ok(of)) = (ran.parse::<i64>(), of.parse::<i64>())
            && matches!(next(1), "test" | "tests")
            && next(2) == "run"
        {
            failed += of - ran;
            continue;
        }
        let Ok(count) = word.parse::<i64>() else {
            continue;
        };
        match (next(1), next(2)) {
            ("passed", _) => passed = count,
            ("flaky", _) => flaky = count,
            ("failed", _) | ("exec", "failed") | ("timed", "out") => failed += count,
            _ => {}
        }
    }
    Some(Counts {
        passed: passed - flaky,
        flaky,
        failed,
    })
}

/// The tests nextest's output names as failed after its summary (FAIL,
/// TIMEOUT, a signal; `TRY 2 FAIL` where it retried one), sorted, once
/// each, comma-joined; empty where there are none.
pub fn failed_names(output: &str) -> String {
    let names: BTreeSet<&str> = output
        .lines()
        .skip_while(|line| !is_summary(line))
        .filter_map(failed_name)
        .filter(|name| !name.is_empty())
        .collect();
    names.into_iter().collect::<Vec<_>>().join(",")
}

/// nextest's words for a failed test, long and short (nextest-runner
/// 0.131's `status_str` and `short_status_str`), each alone or before a
/// space (`FAIL + LEAK`, `ABORT SIG 9`).
const FAILED: [&str; 8] = [
    "FAIL",
    "TIMEOUT",
    "TMT",
    "ABORT",
    "FL+LK",
    "XFAIL",
    "LEAK-FAIL",
    "LKFAIL",
];
/// The signals a retry's short word names alone (`TRY 2 SEGV`).
const SIGNALS: [&str; 15] = [
    "HUP", "INT", "QUIT", "ILL", "TRAP", "ABRT", "BUS", "FPE", "KILL", "USR1", "SEGV", "USR2",
    "PIPE", "ALRM", "TERM",
];

/// Whether a result line's word says the test failed.
fn is_failed(status: &str) -> bool {
    FAILED
        .iter()
        .any(|word| status == *word || status.starts_with(&format!("{word} ")))
        || (status.starts_with("SIG") && status.len() > 3)
        || SIGNALS.contains(&status)
}

/// The test a result line names as failed: `[TRY n ]<a failed word> [time] [(n/m) ]<name>`.
pub(crate) fn failed_name(line: &str) -> Option<&str> {
    let mut rest = line.trim_start_matches(' ');
    if let Some(after) = rest.strip_prefix("TRY ") {
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0
            && let Some(after) = after[digits..].strip_prefix(' ')
        {
            rest = after;
        }
    }
    let (status, rest) = rest.split_once(" [")?;
    if !is_failed(status) {
        return None;
    }
    let mut rest = rest[rest.find(']')? + 1..].strip_prefix(' ')?;
    if let Some(inner) = rest.strip_prefix('(')
        && let Some(close) = inner.find(')')
        && let Some(after) = inner[close + 1..].strip_prefix(' ')
    {
        rest = after;
    }
    Some(rest)
}

/// A browser run's `== <lane>: …` lines as "lane verdict counts", read
/// from the checkout's `root`: green where the lane booted (its
/// `target/e2e/<lane>/boot.txt` says so), ran tests and none failed; red
/// where it did not boot (its summary may be the last run's), passed fewer
/// than none, or did not run, the tests that failed named from its
/// `target/e2e/<lane>/nextest.txt`.
pub fn lane_lines(output: &str, root: &Path) -> Vec<String> {
    lanes_judged(output, root)
        .into_iter()
        .map(|judged| format!("{} {} {}", judged.lane, judged.verdict, judged.words))
        .collect()
}

/// A lane's line: its name, its verdict and its words.
#[derive(Debug)]
pub struct LaneJudged {
    pub lane: String,
    pub verdict: Verdict,
    pub words: String,
}

/// An app lane's line under its summary where the app's new build did not
/// start; the lane is red.
pub const STARTS: &str = "   STARTS: ";

/// The same lines, each judged (`lane_lines` says how); an app lane with a
/// STARTS line under its summary red.
pub fn lanes_judged(output: &str, root: &Path) -> Vec<LaneJudged> {
    let lines: Vec<&str> = output.lines().collect();
    lines
        .iter()
        .enumerate()
        .filter_map(|(at, line)| Some((at, lane_summary(line)?)))
        .map(|(at, summary)| {
            let lane = summary.lane.to_owned();
            let boot = format!("target/e2e/{lane}/boot.txt");
            let booted = read(&root.join(&boot))
                .lines()
                .any(|line| line.starts_with("booted"));
            let starts_failed = lines[at + 1..]
                .iter()
                .take_while(|line| !line.starts_with("== "))
                .any(|line| line.starts_with(STARTS));
            let (verdict, words) = if !booted {
                (Verdict::Red, format!("did not boot ({boot})"))
            } else if summary.failed == 0
                && summary.passed >= 0
                && summary.passed + summary.flaky > 0
                && !starts_failed
            {
                (Verdict::Green, summary.counts.to_owned())
            } else {
                let names =
                    failed_names(&read(&root.join(format!("target/e2e/{lane}/nextest.txt"))));
                let names = if names.is_empty() {
                    names
                } else {
                    format!("; {names}")
                };
                let starts = if starts_failed {
                    "; the app did not start (STARTS)"
                } else {
                    ""
                };
                (Verdict::Red, format!("{}{names}{starts}", summary.counts))
            };
            LaneJudged {
                lane,
                verdict,
                words,
            }
        })
        .collect()
}

/// A lane's summary line, read.
struct LaneSummary<'a> {
    lane: &'a str,
    passed: i64,
    flaky: i64,
    failed: i64,
    counts: &'a str,
}

/// `== <lane>: <n> passed, <n> flaky, <n> failed…` or `== <lane>: did not run…`.
fn lane_summary(line: &str) -> Option<LaneSummary<'_>> {
    let (lane, counts) = line.strip_prefix("== ")?.split_once(": ")?;
    let named = !lane.is_empty()
        && lane
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if !named {
        return None;
    }
    if counts.starts_with("did not run") {
        return Some(LaneSummary {
            lane,
            passed: 0,
            flaky: 0,
            failed: 0,
            counts,
        });
    }
    let (passed, rest) = number(counts, true)?;
    let (flaky, rest) = number(rest.strip_prefix(" passed, ")?, false)?;
    let (failed, rest) = number(rest.strip_prefix(" flaky, ")?, false)?;
    rest.strip_prefix(" failed")?;
    Some(LaneSummary {
        lane,
        passed,
        flaky,
        failed,
        counts,
    })
}

/// The number a text opens with, a minus sign first where `signed`, and
/// the text after it.
fn number(text: &str, signed: bool) -> Option<(i64, &str)> {
    let sign = usize::from(signed && text.starts_with('-'));
    let digits = text[sign..].bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let end = sign + digits;
    Some((text[..end].parse().ok()?, &text[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_counts_a_run_cut_short_as_failed() {
        for (output, said) in [
            (
                "     Summary [   2.000s] 10 tests run: 10 passed (1 flaky), 0 skipped\n",
                Some((9, 1, 0)),
            ),
            (
                "     Summary [ 120.000s] 9 tests run: 7 passed (2 slow, 1 flaky), 1 failed, 1 timed out, 400 skipped\n",
                Some((6, 1, 2)),
            ),
            (
                "     Summary [  60.000s] 3/5 tests run: 2 passed, 1 exec failed, 0 skipped\n",
                Some((2, 0, 3)),
            ),
            (
                "     Summary [ 1.0s] 1 test run: 0 passed, 1 failed\n     Summary [ 2.0s] 1 test run: 1 passed, 0 skipped\n",
                Some((1, 0, 0)),
            ),
            ("the driver did not start\n", None),
        ] {
            let said = said.map(|(passed, flaky, failed)| Counts {
                passed,
                flaky,
                failed,
            });
            assert_eq!(counts(output), said, "{output}");
        }
    }

    #[test]
    fn the_failed_are_named_after_the_summary_alone() {
        let output = "  TRY 1 FAIL [ 1.000s] (───) demo-e2e::e2e moves::b\n     Summary [ 9.000s] 9 tests run: 7 passed, 2 failed\n  TRY 2 FAIL [ 1.000s] (1/9) demo-e2e::e2e moves::b\n        TIMEOUT [ 300.000s] (2/9) demo-e2e::e2e moves::c\n        SIGSEGV [   0.100s] demo::a\n        FAIL [   0.100s] demo::a\n";
        assert_eq!(
            failed_names(output),
            "demo-e2e::e2e moves::b,demo-e2e::e2e moves::c,demo::a"
        );
        assert_eq!(failed_names("no summary\n  FAIL [ 1.0s] demo::a\n"), "");
    }

    #[test]
    fn a_retrys_short_words_and_a_leak_name_the_failed_alone() {
        let output = "     Summary [ 9.000s] 9 tests run: 3 passed, 6 failed\n  TRY 2 TMT [ 1.000s] demo::a\n  TRY 2 SEGV [ 1.000s] demo::b\n  TRY 2 FL+LK [ 1.000s] demo::c\n  FAIL + LEAK [ 1.000s] demo::d\n  ABORT SIG 9 [ 1.000s] demo::e\n  LKFAIL [ 1.000s] demo::f\n  TRY 2 PASS [ 1.000s] demo::g\n  LEAK [ 1.000s] demo::h\n  TIMEOUT-PASS [ 1.000s] demo::i\n  TRY 2 TMPASS [ 1.000s] demo::j\n";
        assert_eq!(
            failed_names(output),
            "demo::a,demo::b,demo::c,demo::d,demo::e,demo::f"
        );
    }
}
