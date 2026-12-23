//! `lane <lane|bar> --on <host> --at <rev> [nextest's arguments]`: a lane
//! or bar run on another Mac at a commit, its lines written here. The hash
//! pushed to the project's repo there (the run origin's where it is on that
//! Mac, else `Developer/<name>-ci`), checked out, npm's packages installed
//! where the project has npm; the lane run there kept awake, its output in
//! `/tmp/<name>-lane-<lane>.txt` there; `lane-lines` judges it there, where
//! its folders are, and each lane's line goes to this Mac's results log,
//! the Mac named as the host's. The caller's `E2E_*` variables go along,
//! but `E2E_LOW` and `E2E_BETA`, this Mac's own folders.

use std::{env, path::Path, process::Stdio};

use crate::{Settings, git, log, steps};

use super::bars;

/// The run there: 0 every lane green, 1 a red lane or none judged, or why
/// it did not start.
pub(super) fn run(
    root: &Path,
    settings: &Settings,
    lane: &str,
    host: &str,
    at: &str,
    given: &[String],
) -> Result<u8, String> {
    if !steps::plain(host, ".-_@") || !steps::plain(lane, ".-_@") {
        return Err(format!("{host} or {lane}: a character a shell would read"));
    }
    if log::mac_of().eq_ignore_ascii_case(host) {
        return Err(format!(
            "this Mac is {host}: run the lane here, without --on"
        ));
    }
    let hash = git::full_hash(root, at).map_err(|error| format!("{error:#}"))?;
    let branch = log::branch_of(Some(root));
    let repo = bars::repo_on(settings.run_origin, settings.name, host);
    git::git(
        root,
        &[
            "push",
            "-q",
            &format!("{host}:{repo}"),
            &format!("{hash}:refs/lanes/{hash}"),
        ],
    )
    .map_err(|error| format!("the hash not pushed to {host}:{repo}: {error:#}"))?;
    let out = format!("/tmp/{}-lane-{lane}.txt", settings.name);
    let mut words = vec![
        "cargo".to_owned(),
        "xtask".to_owned(),
        "lane".to_owned(),
        lane.to_owned(),
    ];
    words.extend(given.iter().map(|word| log::quoted(word)));
    let carried: Vec<String> = env::vars()
        .filter(|(name, _)| name.starts_with("E2E_") && name != "E2E_LOW" && name != "E2E_BETA")
        .map(|(name, value)| format!("{name}={}", log::quoted(&value)))
        .collect();
    let lane_line = format!("{} {} > {out} 2>&1", carried.join(" "), words.join(" "));
    let npm = if settings.npm {
        "zsh -lc 'npm ci --no-audit --no-fund' && "
    } else {
        ""
    };
    // The ref only carries the hash there: gone once checked out, or not.
    let remote = format!(
        "cd {repo} && {{ git checkout -q --force --detach {hash}; checked=$?; git update-ref -d refs/lanes/{hash}; [ $checked = 0 ]; }} && {npm}caffeinate -dimsu zsh -lc {}",
        log::quoted(lane_line.trim_start()),
    );
    let short = hash.get(..8).unwrap_or(&hash);
    println!("shared-ci lane: {lane} on {host} at {short}, its output {host}:{out}");
    // A terminal there, so a stop here hangs the lane up there too.
    let _ = steps::command("ssh")
        .args(["-tt", "-o", "ConnectTimeout=30", host, &remote])
        .stdin(Stdio::null())
        .status()
        .map_err(|error| format!("ssh: {error}"))?;
    if steps::stopped() {
        return Err(super::devices::STOPPED.to_owned());
    }
    // Judged there, where the lanes' folders are.
    let ran = steps::command("ssh")
        .args([
            "-o",
            "ConnectTimeout=30",
            host,
            &format!(
                "cd {repo} && zsh -lc {}",
                log::quoted(&format!("cargo xtask lane-lines {out}"))
            ),
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("ssh: {error}"))?;
    let judged = String::from_utf8_lossy(&ran.stdout).into_owned();
    let lines = lines_of(&judged, lane, &format!("{host}:{out}"));
    let this = env::current_exe().map_err(|error| format!("this binary: {error}"))?;
    let where_ = host.to_uppercase();
    let mut red = false;
    for (run, verdict, words) in &lines {
        red |= verdict != "green";
        let _ = steps::command(&this)
            .args([
                "line", "--at", &hash, "--branch", &branch, "--where", &where_,
            ])
            .args([run, verdict, words])
            .current_dir(root)
            .stdin(Stdio::null())
            .status();
    }
    Ok(u8::from(red))
}

/// Each judged lane's run, verdict and words, from `lane-lines`'s output;
/// none judged, the lane itself red, naming its output.
fn lines_of(judged: &str, lane: &str, output: &str) -> Vec<(String, String, String)> {
    let lines: Vec<(String, String, String)> = judged
        .lines()
        .filter_map(|line| {
            let mut words = line.splitn(3, ' ');
            let run = words.next()?;
            let verdict = words
                .next()
                .filter(|verdict| ["green", "red"].contains(verdict))?;
            Some((
                run.to_owned(),
                verdict.to_owned(),
                words.next().unwrap_or("").to_owned(),
            ))
        })
        .collect();
    if lines.is_empty() {
        vec![(
            lane.to_owned(),
            "red".to_owned(),
            format!("did not run, the lane said no word ({output})"),
        )]
    } else {
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_judged_lane_is_a_line_and_none_is_the_lane_red() {
        let judged = "firefox green 12 passed, 0 flaky, 0 failed\nsafari red did not boot (target/e2e/safari/boot.txt)\nnoise\n";
        assert_eq!(
            lines_of(judged, "high", "m1:/tmp/x"),
            [
                (
                    "firefox".to_owned(),
                    "green".to_owned(),
                    "12 passed, 0 flaky, 0 failed".to_owned()
                ),
                (
                    "safari".to_owned(),
                    "red".to_owned(),
                    "did not boot (target/e2e/safari/boot.txt)".to_owned()
                ),
            ]
        );
        assert_eq!(
            lines_of("", "high", "m1:/tmp/x"),
            [(
                "high".to_owned(),
                "red".to_owned(),
                "did not run, the lane said no word (m1:/tmp/x)".to_owned()
            )]
        );
    }
}
