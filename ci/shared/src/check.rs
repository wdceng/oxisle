//! `check`: the checks a task passes before its commit, by the xtask its
//! working tree pins, from the project's repo.
//!
//! cargo fmt's check, clippy on the workspace and on the browser half
//! (wasm32, the settings' wasm features, where the project has one), the
//! browser tests' crate's fmt and clippy where its folder changed, the
//! app's where its folder changed, the xtask's fmt where `xtask/` changed
//! (a workspace of its own), the JS and CSS lint where a lint path
//! changed, and the scripts' shellcheck where one changed: changed since
//! the branch left main, committed or not, new files too (every file where
//! there is no main to compare with). Its builds in the settings' check
//! folder, never a CARGO_TARGET_DIR the caller set; each check's output in
//! `<that folder>/check/<check>.txt`. Stops at the first check that fails,
//! one line naming it, exit 1; green, one line naming what ran. Exits 2 on
//! a wrong call, 130 stopped.

use std::{
    ffi::OsString,
    fs::{self, File},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};

use crate::{
    Settings,
    git::{self, git},
    glob,
    steps::{self, Outcome},
};

/// A check: its name, its folder, its command.
struct Check {
    name: &'static str,
    dir: PathBuf,
    command: Vec<String>,
}

/// The word `check`.
pub fn check(settings: &Settings, args: &[OsString]) -> Result<u8> {
    if args.len() != 1 {
        eprintln!("usage: cargo xtask check, from the project's repo");
        return Ok(2);
    }
    let root = match git::root_for("check") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    let target = root.join(settings.check_target);
    let out_dir = target.join("check");
    fs::create_dir_all(&out_dir).with_context(|| format!("{} not made", out_dir.display()))?;
    let files = changed(&root, settings);
    let touched = |globs: &[&str]| files.iter().any(|file| glob::any(globs, file));

    let words = |list: &[&str]| {
        list.iter()
            .map(|word| (*word).to_owned())
            .collect::<Vec<_>>()
    };
    let at = |name, dir: &Path, command: Vec<String>| Check {
        name,
        dir: dir.to_owned(),
        command,
    };
    let mut checks = vec![
        at(
            "fmt",
            &root,
            words(&["cargo", "fmt", "--all", "--", "--check"]),
        ),
        at(
            "clippy",
            &root,
            words(&[
                "cargo",
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ]),
        ),
    ];
    if let Some(features) = settings.wasm_features {
        let mut command = words(&["cargo", "clippy"]);
        for package in settings.wasm_packages {
            command.extend(words(&["-p", package]));
        }
        command.extend(words(&[
            "--lib",
            "--target",
            "wasm32-unknown-unknown",
            "--no-default-features",
            "--features",
            features,
            "--",
            "-D",
            "warnings",
        ]));
        checks.push(at("clippy-wasm", &root, command));
    }
    if let Some(e2e) = settings.e2e
        && touched(&[&format!("{e2e}/*")])
    {
        let dir = root.join(e2e);
        checks.push(at(
            "e2e-fmt",
            &dir,
            words(&["cargo", "fmt", "--all", "--", "--check"]),
        ));
        checks.push(at(
            "e2e-clippy",
            &dir,
            words(&["cargo", "clippy", "--all-targets", "--", "-D", "warnings"]),
        ));
    }
    if let Some(app) = settings.app
        && touched(&[&format!("{app}/*")])
    {
        let dir = root.join(app);
        checks.push(at(
            "app-fmt",
            &dir,
            words(&["cargo", "fmt", "--all", "--", "--check"]),
        ));
        checks.push(at(
            "app-clippy",
            &dir,
            words(&[
                "cargo",
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ]),
        ));
    }
    // The xtask is a workspace of its own, which the root's fmt never
    // reaches; its package alone, since `--all` takes a path dependency too.
    if touched(&["xtask/*"]) {
        checks.push(at(
            "xtask-fmt",
            &root.join("xtask"),
            words(&["cargo", "fmt", "--", "--check"]),
        ));
    }
    if !settings.lint_paths.is_empty() && touched(settings.lint_paths) {
        checks.push(at("lint", &root, words(&["npm", "run", "lint"])));
    }
    // Every script, tracked or new, but the settings' skips, where one changed.
    if touched(&["*.sh"]) {
        let listed = git(
            &root,
            &[
                "ls-files",
                "--cached",
                "--others",
                "--exclude-standard",
                "*.sh",
            ],
        )
        .unwrap_or_default();
        let scripts: Vec<String> = listed
            .lines()
            .filter(|script| !script.is_empty() && !settings.shellcheck_skip.contains(script))
            .map(str::to_owned)
            .collect();
        if !scripts.is_empty() {
            let mut command = words(&["shellcheck", "-x", "-S", "warning", "-P", "ci"]);
            command.extend(scripts);
            checks.push(at("shellcheck", &root, command));
        }
    }

    let mut ran = Vec::new();
    for check in checks {
        let out = out_dir.join(format!("{}.txt", check.name));
        let file = File::create(&out).with_context(|| format!("{} not made", out.display()))?;
        let errors = file.try_clone().context("the output not shared")?;
        let (program, args) = check.command.split_first().context("an empty check")?;
        let outcome = steps::run(
            steps::command(program)
                .args(args)
                .current_dir(&check.dir)
                .env("CARGO_TARGET_DIR", &target)
                .stdout(file)
                .stderr(errors),
            None,
        );
        match outcome {
            Ok(Outcome::Stopped) => return Ok(130),
            Ok(Outcome::Exited(status)) if status.success() => ran.push(check.name),
            Err(error) => {
                eprintln!("shared-ci check: red at {}: {error:#}", check.name);
                return Ok(1);
            }
            Ok(_) => {
                eprintln!(
                    "shared-ci check: red at {}: {} ({})",
                    check.name,
                    check.command.join(" "),
                    out.display()
                );
                return Ok(1);
            }
        }
    }
    println!("shared-ci check: green: {}", ran.join(" "));
    Ok(0)
}

/// The files changed since the branch left main, committed or not, and the
/// new ones; every file where there is no main to compare with.
fn changed(root: &Path, settings: &Settings) -> Vec<String> {
    let main = format!("{}/{}", settings.remote, settings.main);
    let listed = match git(root, &["merge-base", "HEAD", &main]) {
        Ok(base) => {
            let diff =
                git(root, &["diff", "--no-renames", "--name-only", &base]).unwrap_or_default();
            let new =
                git(root, &["ls-files", "--others", "--exclude-standard"]).unwrap_or_default();
            format!("{diff}\n{new}")
        }
        Err(_) => git(root, &["ls-files"]).unwrap_or_default(),
    };
    listed
        .lines()
        .filter(|file| !file.is_empty())
        .map(str::to_owned)
        .collect()
}
