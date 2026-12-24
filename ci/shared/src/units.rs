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

/// Swift Testing's: its `Test run with N tests` lines, one a test bundle,
/// the failed its tests' own `Test x() failed` lines.
fn swift_testing_counts(output: &str) -> Option<(u32, u32)> {
    let runs: Vec<u32> = output
        .lines()
        .filter_map(|line| {
            let rest = line.split_once("Test run with ")?.1;
            rest.split(' ').next()?.parse().ok()
        })
        .collect();
    if runs.is_empty() {
        return None;
    }
    let run: u32 = runs.iter().sum();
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

/// XCTest's: its `Executed N tests, with [S tests skipped and ]F failures`
/// lines, the skipped neither passed nor failed. Each suite ends with one:
/// a test bundle's whole run's are summed (`All tests`, `Selected tests`),
/// the last taken where none is named.
fn xctest_counts(output: &str) -> Option<(u32, u32)> {
    let first = |words: &str| words.split(' ').next()?.parse::<u32>().ok();
    let executed = |line: &str| {
        let run = first(line.trim().strip_prefix("Executed ")?)?;
        let with = line.split_once("with ")?.1;
        let (skipped, failures) = match with.split_once(" skipped and ") {
            Some((skipped, failures)) => (first(skipped)?, failures),
            None => (0, with),
        };
        let failed = first(failures)?;
        Some((run.saturating_sub(failed + skipped), failed))
    };
    let (mut whole, mut last, mut bundles) = (false, None, None);
    for line in output.lines() {
        if let Some(suite) = line.trim().strip_prefix("Test Suite '") {
            whole = suite.starts_with("All tests'") || suite.starts_with("Selected tests'");
        } else if let Some((passed, failed)) = executed(line) {
            last = Some((passed, failed));
            if whole {
                let (before, broke) = bundles.unwrap_or_default();
                bundles = Some((before + passed, broke + failed));
            }
        }
    }
    bundles.or(last)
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
        // The skipped are neither passed nor failed.
        assert_eq!(
            xcode_counts("Executed 5 tests, with 2 tests skipped and 0 failures (0 unexpected)"),
            Some((3, 0))
        );
        assert_eq!(
            xcode_counts("Executed 5 tests, with 1 test skipped and 1 failure (0 unexpected)"),
            Some((3, 1))
        );
    }

    #[test]
    fn two_test_bundles_are_summed() {
        let bundle = |name: &str, whole: &str, run: u32, failed: u32, swift: u32| {
            format!(
                "Test Suite '{whole}' started at 2026-12-24 10:00:00.000.\nTest Suite '{name}.xctest' started at 2026-12-24 10:00:00.000.\nTest Suite '{name}Tests' passed at 2026-12-24 10:00:00.100.\n\t Executed {run} tests, with {failed} failures (0 unexpected) in 0.1 (0.1) seconds\nTest Suite '{name}.xctest' passed at 2026-12-24 10:00:00.100.\n\t Executed {run} tests, with {failed} failures (0 unexpected) in 0.1 (0.1) seconds\nTest Suite '{whole}' passed at 2026-12-24 10:00:00.100.\n\t Executed {run} tests, with {failed} failures (0 unexpected) in 0.1 (0.1) seconds\n✔ Test run with {swift} tests in 1 suite passed after 0.1 seconds.\n"
            )
        };
        let output =
            bundle("App", "All tests", 5, 1, 2) + &bundle("Core", "Selected tests", 3, 0, 4);
        assert_eq!(xcode_counts(&output), Some((13, 1)));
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
