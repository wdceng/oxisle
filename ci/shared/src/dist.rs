//! `dist <deploy>`: the Mac's half of a deploy build, from the project's
//! root. The deploy's secrets file there; no edit not committed outside the
//! carry paths; on `production` the advisories green and no placeholder in
//! the sources, or, all of them listed, one `y` at the terminal (refused
//! where there is none); then the release front end,
//! within the settings' budget, the server binary for Linux (`cargo
//! zigbuild`, glibc 2.31, in `target/zig`, `BUILD_SHA` its commit), and
//! `dist/` made afresh: the binary, `hash.txt` and `site/`. The server's
//! half stays the project's.

use std::{env, ffi::OsString, fs, io::IsTerminal, path::Path};

use anyhow::{Context, Result};

use crate::{
    Release, Settings, advisories, carry, git, log, prepare::copied, release, steps, words,
};

const USAGE: &str = "usage: cargo xtask dist <deploy>, from the project's root";

/// The server's target: Linux, glibc 2.31 or newer.
const TARGET: &str = "x86_64-unknown-linux-gnu";

/// The word `dist`: 0 with `dist/` ready, 1 on a refused gate, a failed
/// build's exit, 2 on a wrong call or with no release.
pub fn dist(settings: &Settings, args: &[OsString]) -> Result<u8> {
    let deploy = match args {
        [_, deploy] => deploy.to_str(),
        _ => None,
    };
    let Some(deploy) = deploy else {
        eprintln!("{USAGE}");
        return Ok(2);
    };
    let Some(release) = settings.release else {
        return Ok(words::missing("dist", "release", "release"));
    };
    let Some(&(_, secrets)) = release.deploys.iter().find(|(name, _)| *name == deploy) else {
        let names: Vec<&str> = release.deploys.iter().map(|(name, _)| *name).collect();
        eprintln!(
            "{USAGE}; the deploys: {}",
            if names.is_empty() {
                "none".to_owned()
            } else {
                names.join(", ")
            }
        );
        return Ok(2);
    };
    let root = match git::root_for("dist") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    if !root.join(secrets).is_file() {
        eprintln!("shared-ci dist: {secrets} is missing");
        return Ok(1);
    }
    // The last deploy's gone first, so a red one leaves none to upload.
    let dist = root.join("dist");
    if dist.exists() {
        fs::remove_dir_all(&dist).with_context(|| format!("{} not removed", dist.display()))?;
    }
    if carry::edited("dist", &root, settings)? {
        return Ok(1);
    }
    if deploy == "production" {
        let gated = gates(&root, settings, &release)?;
        if gated != 0 {
            return Ok(gated);
        }
    }
    let built = release::built(&root, &release, true)?;
    if built != 0 {
        eprintln!("shared-ci dist: the release front end did not build ({built})");
        return Ok(built);
    }
    if !release::within_budget(&root, &release, "dist")? {
        return Ok(1);
    }
    let built = server(&root)?;
    if built != 0 {
        eprintln!("shared-ci dist: the server binary did not build ({built})");
        return Ok(built);
    }
    let files = filled(&root, &dist, &release)?;
    println!(
        "shared-ci dist: {deploy} in dist/: {}, hash.txt, site/ ({files} files)",
        release.binary
    );
    Ok(0)
}

/// Production's gates: the advisories green, then no placeholder left, or
/// the person at the terminal builds with them.
fn gates(root: &Path, settings: &Settings, release: &Release) -> Result<u8> {
    let out = root.join("target/dist/advisories.txt");
    fs::create_dir_all(out.parent().context("the advisories' folder")?)
        .with_context(|| format!("{} not made", out.display()))?;
    match advisories::judged(root, settings, &out) {
        None => return Ok(130),
        Some((log::Verdict::Green, _)) => {}
        Some((_, words)) => {
            eprintln!("shared-ci dist: the advisories are red: {words}");
            return Ok(1);
        }
    }
    let Some((pattern, paths)) = release.placeholders else {
        return Ok(0);
    };
    // A missing path is grep's error (2), whatever it found.
    let paths: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|path| root.join(path).exists())
        .collect();
    if paths.is_empty() {
        return Ok(0);
    }
    let mut grep = steps::command("grep");
    grep.current_dir(root)
        .args(["-rnE", pattern, "--"])
        .args(&paths);
    let (outcome, found, errors) =
        steps::captured(&mut grep, None, &env::temp_dir()).map_err(anyhow::Error::msg)?;
    match outcome {
        steps::Outcome::Stopped => return Ok(130),
        outcome => match outcome.code() {
            0 => {}
            1 => return Ok(0),
            code => {
                eprintln!(
                    "shared-ci dist: the placeholders' grep failed ({code}): {}",
                    errors.trim()
                );
                return Ok(1);
            }
        },
    }
    print!("{found}");
    let left = match found.lines().count() {
        1 => "1 placeholder left".to_owned(),
        several => format!("{several} placeholders left"),
    };
    if !std::io::stdin().is_terminal() {
        eprintln!("shared-ci dist: {left} ({pattern}), above");
        return Ok(1);
    }
    match steps::asked(&format!(
        "shared-ci dist: {left} ({pattern}), above. Build for production anyway? [y/N] "
    )) {
        None => Ok(130),
        Some(said) if said.trim().eq_ignore_ascii_case("y") => Ok(0),
        Some(_) => {
            eprintln!("shared-ci dist: not built, nothing in dist/");
            Ok(1)
        }
    }
}

/// The server binary built for Linux in `target/zig`: its exit.
fn server(root: &Path) -> Result<u8> {
    let sha = git::git(root, &["describe", "--always", "--dirty"])?;
    let mut build = steps::command("cargo");
    build
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("target/zig"))
        .env("BUILD_SHA", sha.trim())
        .args(["zigbuild", "--release", "--target"])
        .arg(format!("{TARGET}.2.31"));
    match steps::run(&mut build, None)? {
        steps::Outcome::Stopped => Ok(130),
        outcome => Ok(outcome.code()),
    }
}

/// `dist/` filled: the binary, `hash.txt` and the site; the site's file
/// count.
fn filled(root: &Path, dist: &Path, release: &Release) -> Result<usize> {
    fs::create_dir_all(dist).with_context(|| format!("{} not made", dist.display()))?;
    let binary = root
        .join("target/zig")
        .join(TARGET)
        .join("release")
        .join(release.binary);
    copied(&binary, &dist.join(release.binary))?;
    copied(
        &release::target_dir(root).join("release/hash.txt"),
        &dist.join("hash.txt"),
    )?;
    tree(&root.join(release.site_root), &dist.join("site"))
}

/// A folder copied with its files, Finder's `.DS_Store` left out: the
/// files copied.
fn tree(from: &Path, to: &Path) -> Result<usize> {
    fs::create_dir_all(to).with_context(|| format!("{} not made", to.display()))?;
    let mut files = 0;
    for entry in fs::read_dir(from).with_context(|| format!("{} not read", from.display()))? {
        let entry = entry.with_context(|| format!("{} not read", from.display()))?;
        let path = entry.path();
        let into = to.join(entry.file_name());
        if entry.file_name() == ".DS_Store" {
            continue;
        }
        if entry
            .file_type()
            .with_context(|| format!("{} not read", path.display()))?
            .is_dir()
        {
            files += tree(&path, &into)?;
        } else {
            copied(&path, &into)?;
            files += 1;
        }
    }
    Ok(files)
}
