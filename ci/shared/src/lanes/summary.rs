//! A lane's summary from nextest's output: its `== <lane>:` line (a skipped
//! test is a pass to nextest, counted apart from the lane's skipped.txt),
//! the engine its driver said, the tests that failed or were flaky, the
//! five slowest, and where the failed pages are kept.

use std::{collections::BTreeSet, fmt::Write as _, fs, path::Path};

use crate::nextest;

/// A file's lines, each once, in order.
fn unique(path: &Path) -> BTreeSet<String> {
    nextest::read(path).lines().map(str::to_owned).collect()
}

/// A line of nextest's naming a test that failed or was flaky, a try's
/// number before it where it retried.
fn names_a_failure(line: &str) -> bool {
    let mut rest = line.trim_start_matches(' ');
    if let Some(tried) = rest.strip_prefix("TRY ") {
        let digits = tried.bytes().take_while(u8::is_ascii_digit).count();
        match tried[digits..].strip_prefix(' ') {
            Some(after) if digits > 0 => rest = after,
            _ => return false,
        }
    }
    let Some((word, _)) = rest.split_once(' ') else {
        return false;
    };
    matches!(word, "FAIL" | "XFAIL" | "FLAKY" | "TIMEOUT")
        || word
            .strip_prefix("SIG")
            .is_some_and(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_uppercase()))
}

/// A passed test's line as its time and name, `   31.293 s  shop::b`, with
/// its seconds to sort by.
fn timed(line: &str) -> Option<(f64, String)> {
    let rest = line.strip_prefix(' ')?.trim_start_matches(' ');
    let rest = rest.strip_prefix("PASS [")?.trim_start_matches(' ');
    let (seconds, rest) = rest.split_once("s] (")?;
    let (_, rest) = rest.split_once(") ")?;
    let (_, name) = rest.split_once(' ')?;
    let value = seconds.parse().ok()?;
    Some((value, format!("   {seconds} s  {name}")))
}

/// The lane's summary: `folder` the lane's own, `output` nextest's text.
pub fn said(folder: &Path, lane: &str, output: &str) -> String {
    let Some(counts) = nextest::counts(output) else {
        return format!(
            "== {lane}: did not run, nextest left no summary (target/e2e/{lane}/nextest.txt)\n"
        );
    };
    let skipped = unique(&folder.join("skipped.txt")).len();
    let skipped = i64::try_from(skipped).unwrap_or(i64::MAX);
    let mut said = format!(
        "== {lane}: {} passed, {} flaky, {} failed, {skipped} skipped\n",
        counts.passed - skipped,
        counts.flaky,
        counts.failed
    );
    // The engine the tests really talked to, as its first session said it.
    if let Some(engine) = nextest::read(&folder.join("engine.txt")).lines().next() {
        let _ = writeln!(said, "   engine: {engine}");
    }
    // A lane whose driver stopped opening sessions: said once, with why,
    // the tests it never ran left out of the failures below.
    let broken = folder.join("no-session.txt");
    let not_run = unique(&folder.join("not-run.txt"));
    if broken.is_file() {
        let text = nextest::read(&broken);
        let mut lines = text.lines();
        let since = lines.next().unwrap_or_default();
        let why: String = lines.next().unwrap_or_default().chars().take(200).collect();
        let _ = writeln!(
            said,
            "   BROKEN: no session since {since} ({why}), {} tests not run",
            not_run.len()
        );
    }
    // An app lane whose new build did not start: red whatever its tests said.
    if let Some(starts) = super::app::starts_said(folder) {
        said.push_str(&starts);
    }
    for line in output
        .lines()
        .skip_while(|line| !line.trim_start_matches(' ').starts_with("Summary ["))
        .filter(|line| names_a_failure(line))
        .filter(|line| {
            !broken.is_file() || !not_run.iter().any(|test| line.contains(test.as_str()))
        })
    {
        let _ = writeln!(said, "{line}");
    }
    // The lane's emulator's crash, where it had one.
    for line in nextest::read(&folder.join("crash.txt")).lines() {
        let _ = writeln!(said, "   {line}");
    }
    // The five slowest, so a test that grows slow shows without a search.
    let mut slowest: Vec<(f64, String)> = output.lines().filter_map(timed).collect();
    slowest.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, line) in slowest.into_iter().take(5) {
        let _ = writeln!(said, "{line}");
    }
    if fs::read_dir(folder.join("failures")).is_ok_and(|mut files| files.next().is_some()) {
        let _ = writeln!(
            said,
            "   what the failed pages showed: target/e2e/{lane}/failures/"
        );
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_line_is_known_by_its_word() {
        for line in [
            "        FAIL [   1.000s] (7/9) demo-e2e::e2e shop::g",
            "  TRY 2 FAIL [  24.055s] (1/2) demo-e2e::e2e a",
            "  TRY 2 TIMEOUT [ 300.000s] (2/2) demo-e2e::e2e b",
            "     SIGSEGV [   1.000s] x",
            "     FLAKY 2/2 [   1.000s] x",
        ] {
            assert!(names_a_failure(line), "{line}");
        }
        for line in [
            "        PASS [   1.000s] (1/9) x",
            "  TRY FAIL x",
            "     SIG x",
            "error: test run failed",
        ] {
            assert!(!names_a_failure(line), "{line}");
        }
    }

    #[test]
    fn a_passed_line_is_its_time_and_name() {
        assert_eq!(
            timed("        PASS [  31.293s] (2/9) demo-e2e::e2e shop::b"),
            Some((31.293, "   31.293 s  shop::b".to_owned()))
        );
        assert_eq!(timed("PASS [  31.293s] (2/9) demo-e2e::e2e shop::b"), None);
    }

    #[test]
    fn a_lanes_summary_counts_its_skips_apart_and_names_its_failures() {
        let folder = std::env::temp_dir().join(format!("lane-summary-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        fs::write(folder.join("skipped.txt"), "a: no\na: no\nb: no\n").expect("skips");
        let output = "        PASS [   2.000s] (1/4) demo-e2e::e2e shop::a\n        PASS [   9.500s] (2/4) demo-e2e::e2e shop::b\n        FAIL [   1.000s] (3/4) demo-e2e::e2e shop::c\n     Summary [  12.500s] 4 tests run: 3 passed, 1 failed, 0 skipped\n        FAIL [   1.000s] (3/4) demo-e2e::e2e shop::c\n";
        let said = said(&folder, "firefox", output);
        let _ = fs::remove_dir_all(&folder);
        assert_eq!(
            said,
            "== firefox: 1 passed, 0 flaky, 1 failed, 2 skipped\n        FAIL [   1.000s] (3/4) demo-e2e::e2e shop::c\n   9.500 s  shop::b\n   2.000 s  shop::a\n"
        );
        let broken = folder.with_extension("broken");
        fs::create_dir_all(&broken).expect("a folder");
        fs::write(
            broken.join("no-session.txt"),
            "2026-12-20 01:00\nsession refused\n",
        )
        .expect("the mark");
        fs::write(broken.join("not-run.txt"), "shop::c\n").expect("not run");
        fs::write(broken.join("crash.txt"), "FATAL EXCEPTION\n").expect("a crash");
        let said = super::said(&broken, "android", output);
        let _ = fs::remove_dir_all(&broken);
        assert_eq!(
            said,
            "== android: 3 passed, 0 flaky, 1 failed, 0 skipped\n   BROKEN: no session since 2026-12-20 01:00 (session refused), 1 tests not run\n   FATAL EXCEPTION\n   9.500 s  shop::b\n   2.000 s  shop::a\n"
        );
        assert_eq!(
            super::said(Path::new("/nowhere"), "firefox", "no summary"),
            "== firefox: did not run, nextest left no summary (target/e2e/firefox/nextest.txt)\n"
        );
    }
}
