//! The phones' unit tests' counts, as a run's line says them: Xcode's
//! from its summary, Gradle's from its JUnit results.

use std::{fs, path::Path};

/// Passed and failed from xcodebuild's output: XCTest's and Swift
/// Testing's summed; `None` where neither summed up a run.
pub fn xcode_counts(output: &str) -> Option<(u32, u32)> {
    match (xctest_counts(output), swift_testing_counts(output)) {
        (None, None) => None,
        (xctest, swift) => {
            let (a, b) = xctest.unwrap_or_default();
            let (c, d) = swift.unwrap_or_default();
            Some((a + c, b + d))
        }
    }
}

/// Swift Testing's: its last `Test run with N tests` line, the failed its
/// tests' own `Test x() failed` lines.
fn swift_testing_counts(output: &str) -> Option<(u32, u32)> {
    let run: u32 = output.lines().rev().find_map(|line| {
        let rest = line.split_once("Test run with ")?.1;
        rest.split(' ').next()?.parse().ok()
    })?;
    let failed = output
        .lines()
        .filter(|line| {
            line.split_once("Test ").is_some_and(|(_, rest)| {
                !rest.starts_with("run ") && rest.contains(" failed after")
            })
        })
        .count();
    let failed = u32::try_from(failed).unwrap_or(u32::MAX);
    Some((run.saturating_sub(failed), failed))
}

/// XCTest's: its last `Executed N tests, with F failures` line.
fn xctest_counts(output: &str) -> Option<(u32, u32)> {
    output.lines().rev().find_map(|line| {
        let rest = line.trim().strip_prefix("Executed ")?;
        let (run, rest) = rest.split_once(" test")?;
        let failed = rest.split_once("with ")?.1.split(' ').next()?;
        let run: u32 = run.parse().ok()?;
        let failed: u32 = failed.parse().ok()?;
        Some((run.saturating_sub(failed), failed))
    })
}

/// Passed and failed summed over a Gradle task's `TEST-*.xml` results;
/// `None` where there are none.
pub fn gradle_counts(results: &Path) -> Option<(u32, u32)> {
    let mut found = false;
    let (mut run, mut failed) = (0, 0);
    for entry in fs::read_dir(results).ok()?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !(name.starts_with("TEST-") && name.ends_with(".xml")) {
            continue;
        }
        let Ok(text) = fs::read_to_string(entry.path()) else {
            continue;
        };
        let Some(suite) = text.split("<testsuite ").nth(1) else {
            continue;
        };
        let head = suite.split('>').next().unwrap_or_default();
        let count = |key: &str| -> u32 {
            head.split_once(&format!(" {key}=\""))
                .or_else(|| {
                    head.strip_prefix(&format!("{key}=\""))
                        .map(|rest| ("", rest))
                })
                .and_then(|(_, rest)| rest.split('"').next()?.parse().ok())
                .unwrap_or(0)
        };
        found = true;
        let skipped = count("skipped");
        run += count("tests").saturating_sub(skipped);
        failed += count("failures") + count("errors");
    }
    found.then(|| (run.saturating_sub(failed), failed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xcodes_last_summary_gives_its_counts() {
        let output = "Test Suite 'A' passed.\n\t Executed 3 tests, with 0 failures (0 unexpected) in 0.01 seconds\nTest Suite 'All tests' failed.\n\t Executed 12 tests, with 2 failures (0 unexpected) in 0.2 (0.3) seconds\n** TEST FAILED **\n";
        assert_eq!(xcode_counts(output), Some((10, 2)));
        assert_eq!(
            xcode_counts("Executed 1 test, with 0 failures (0 unexpected)"),
            Some((1, 0))
        );
        assert_eq!(xcode_counts("** BUILD FAILED **"), None);
    }

    #[test]
    fn swift_testings_run_is_counted_beside_an_empty_xctest() {
        let passed = "\t Executed 0 tests, with 0 failures (0 unexpected) in 0.000 (0.001) seconds\n◇ Test run started.\n✔ Test a() passed after 0.028 seconds.\n✔ Suite AccountTests passed after 0.062 seconds.\n✔ Test run with 7 tests in 1 suite passed after 0.066 seconds.\n** TEST SUCCEEDED **\n";
        assert_eq!(xcode_counts(passed), Some((7, 0)));
        let failed = "✔ Test a() passed after 0.1 seconds.\n✘ Test b() recorded an issue at A.swift:9:5: Expectation failed\n✘ Test b() failed after 0.1 seconds with 1 issue.\n✘ Test c(x:) failed after 0.1 seconds with 2 issues.\n✘ Suite S failed after 0.2 seconds with 3 issues.\n✘ Test run with 3 tests in 1 suite failed after 0.2 seconds with 3 issues.\n** TEST FAILED **\n";
        assert_eq!(xcode_counts(failed), Some((1, 2)));
        let both = "Executed 2 tests, with 1 failure (0 unexpected)\n✔ Test run with 4 tests in 1 suite passed after 0.1 seconds.\n";
        assert_eq!(xcode_counts(both), Some((5, 1)));
    }

    #[test]
    fn gradles_results_are_summed_over_its_suites() {
        let folder = std::env::temp_dir().join(format!("shared-ci-units-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        fs::write(
            folder.join("TEST-a.WaitingTest.xml"),
            "<?xml version=\"1.0\"?>\n<testsuite name=\"a.WaitingTest\" tests=\"8\" skipped=\"1\" failures=\"1\" errors=\"0\">\n</testsuite>",
        )
        .expect("a result");
        fs::write(
            folder.join("TEST-a.PushServiceTest.xml"),
            "<testsuite name=\"a.PushServiceTest\" tests=\"4\" skipped=\"0\" failures=\"0\" errors=\"1\"></testsuite>",
        )
        .expect("a result");
        fs::write(folder.join("binary.bin"), "x").expect("another file");
        assert_eq!(gradle_counts(&folder), Some((9, 2)));
        fs::remove_dir_all(&folder).expect("cleaned");
        assert_eq!(gradle_counts(&folder), None);
    }
}
