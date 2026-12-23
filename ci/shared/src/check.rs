//! `check`: the checks a task passes before its commit, by the xtask its
//! working tree pins, from the project's repo.
//!
//! cargo fmt's check, clippy on the workspace and on the browser half
//! (wasm32, the settings' wasm features, where the project has one), the
//! browser tests' crate's fmt and clippy where its folder changed, the
//! app's where its folder changed, the xtask's fmt where `xtask/` changed
//! (a workspace of its own), the JS and CSS lint where a lint path
//! changed, the native apps' Swift and Kotlin lint where a path of theirs
//! changed, and the scripts' shellcheck where one changed: changed since
//! the branch left main, committed or not, new files too (every file where
//! there is no main to compare with). First, every script tracked or new is
//! refused unless the settings' `scripts` allow or keep it. Its builds in the settings' check
//! folder, never a CARGO_TARGET_DIR the caller set; each check's output in
//! `<that folder>/check/<check>.txt`. Stops at the first check that fails,
//! one line naming it, exit 1; green, one line naming what ran. Exits 2 on
//! a wrong call, 130 stopped.

use std::{
    ffi::OsString,
    fs::{self, File},
    io::Read,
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
    let scripts = scripts(&root, settings);
    if !scripts.is_empty() {
        let or_kept = if settings.scripts.kept {
            format!(", or give it a line \"{KEPT}<why>\"")
        } else {
            String::new()
        };
        eprintln!(
            "shared-ci check: red at scripts: {}: a script; write it in Rust (a shared CI word or the xtask), or allow it in the settings' scripts{or_kept}",
            scripts.join(" ")
        );
        return Ok(1);
    }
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
    if let Some(native) = settings.native
        && touched(native.paths)
    {
        if !native.swift_lint.is_empty() {
            let mut command = words(&["swift", "format", "lint", "--strict", "-r"]);
            command.extend(words(native.swift_lint));
            checks.push(at("native-swift-lint", &root, command));
        }
        if !native.kotlin_lint.is_empty() {
            if !steps::on_path("ktlint") {
                eprintln!(
                    "shared-ci check: red at native-kotlin-lint: ktlint is not on the PATH (brew install ktlint)"
                );
                return Ok(1);
            }
            let mut command = words(&["ktlint"]);
            for dir in native.kotlin_lint {
                command.push(format!("{dir}/**/*.kt"));
                command.push(format!("{dir}/**/*.kts"));
            }
            checks.push(at("native-kotlin-lint", &root, command));
        }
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

/// The line that keeps a script, where the settings let it, its reason
/// after it.
const KEPT: &str = "# shell kept: ";

/// A script's extensions.
const SCRIPT_EXTENSIONS: &[&str] = &[
    "sh", "bash", "zsh", "fish", "py", "rb", "pl", "ps1", "bat", "cmd",
];

/// Every script tracked or new (untracked, not ignored), but those the
/// settings allow or, where they let it, a kept line keeps.
fn scripts(root: &Path, settings: &Settings) -> Vec<String> {
    // Names as they are, never quoted, so each file opens.
    let listed = |more: &[&str]| {
        let args = [&["-c", "core.quotePath=false", "ls-files"], more].concat();
        git(root, &args).unwrap_or_default()
    };
    let tracked = listed(&[]);
    let new = listed(&["--others", "--exclude-standard"]);
    let mut scripts: Vec<String> = tracked
        .lines()
        .chain(new.lines())
        .filter(|file| !file.is_empty() && !glob::any(settings.scripts.allowed, file))
        .filter(|file| {
            let path = root.join(file);
            path.is_file() && is_script(root, file, &first_line(&path))
        })
        .filter(|file| {
            !(settings.scripts.kept
                && kept(&fs::read_to_string(root.join(file)).unwrap_or_default()))
        })
        .map(str::to_owned)
        .collect();
    scripts.sort();
    scripts.dedup();
    scripts
}

/// A file's first line, from its first bytes alone.
fn first_line(path: &Path) -> String {
    let mut head = Vec::new();
    let _ = File::open(path).and_then(|file| file.take(256).read_to_end(&mut head));
    String::from_utf8_lossy(&head)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// A script by its name or its first line (`#!`, not Rust's `#![`), or a
/// Swift file outside a Swift package and an Xcode project's folder.
fn is_script(root: &Path, file: &str, first: &str) -> bool {
    let extension = Path::new(file)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    SCRIPT_EXTENSIONS.contains(&extension.as_str())
        || (first.starts_with("#!") && !first.starts_with("#!["))
        || (extension == "swift" && !in_swift_project(root, file))
}

/// Whether a folder above the file holds a `Package.swift` or an
/// `.xcodeproj`.
fn in_swift_project(root: &Path, file: &str) -> bool {
    Path::new(file).ancestors().skip(1).any(|dir| {
        let dir = root.join(dir);
        dir.join("Package.swift").is_file()
            || fs::read_dir(&dir).is_ok_and(|entries| {
                entries
                    .flatten()
                    .any(|entry| entry.path().extension().is_some_and(|x| x == "xcodeproj"))
            })
    })
}

/// A script with a kept line and its reason.
fn kept(text: &str) -> bool {
    text.lines().any(|line| {
        line.trim_start()
            .strip_prefix(KEPT)
            .is_some_and(|why| !why.trim().is_empty())
    })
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{is_script, kept};

    #[test]
    fn a_script_is_known_by_its_name_or_its_first_line() {
        let root = Path::new("/nowhere");
        for file in [
            "a.sh", "a.bash", "a.zsh", "a.fish", "a.py", "a.rb", "a.pl", "a.ps1", "a.bat", "A.CMD",
        ] {
            assert!(is_script(root, &format!("tools/{file}"), ""), "{file}");
        }
        assert!(is_script(root, "tools/a", "#!/usr/bin/env bash"));
        assert!(is_script(root, "tools/a", "#!/usr/bin/env python3"));
        assert!(is_script(root, "tools/a.swift", "import Foundation"));
        assert!(!is_script(root, "src/lib.rs", "#![forbid(unsafe_code)]"));
        assert!(!is_script(root, "src/lib.rs", "// bash"));
        assert!(!is_script(root, "build.gradle.kts", "plugins {"));
    }

    #[test]
    fn only_a_kept_line_with_its_reason_keeps_a_script() {
        assert!(kept("#!/bin/sh\n# shell kept: the box has no Rust\n"));
        assert!(!kept("#!/bin/sh\n# shell kept: \n"));
        assert!(!kept("#!/bin/sh\necho kept\n"));
    }
}
