//! The release build, as a deploy builds it, from the project's root:
//! `wasm-size`, each of its `pkg/` files' size, raw and gzipped (`gzip
//! -9`), held to the settings' budget, and `release-try`, the release
//! server started beside the watch loop, on its own port, site folder and
//! database.

use std::{
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
};

use anyhow::{Context, Result};

use crate::{Release, Settings, git, lanes, prepare, steps, words};

const USAGE: &str = "usage: cargo xtask wasm-size, from the project's root";

/// The watch loop's command line: cargo runs its plugin as
/// `cargo-leptos leptos watch`.
const WATCH_LOOP: &str = "cargo-leptos (leptos )?watch|cargo leptos watch";

/// Whether a cargo-leptos watch loop runs in this checkout, said for
/// `word`, which builds in the loop's own target.
pub fn beside_the_loop(root: &Path, word: &str) -> bool {
    let Ok(found) = steps::command("pgrep").args(["-f", WATCH_LOOP]).output() else {
        return false;
    };
    let here = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let runs = String::from_utf8_lossy(&found.stdout)
        .lines()
        .filter_map(|pid| pid.trim().parse::<u32>().ok())
        .any(|pid| steps::cwd_of(pid).is_some_and(|cwd| cwd.starts_with(&here)));
    if runs {
        eprintln!(
            "shared-ci {word}: this project's watch loop runs: stop it first (the build shares its target)"
        );
    }
    runs
}

/// The release try's database, kept or copied afresh.
const TRY_DATABASE: &str = "target/release-try.sqlite";

/// The release build into its own site folder, files hashed, the front
/// end alone where `front_only`: its exit.
pub fn built(root: &Path, release: &Release, front_only: bool) -> Result<u8> {
    built_into(root, release, release.site_root, front_only)
}

/// The same build into the site folder `site_root`.
pub fn built_into(root: &Path, release: &Release, site_root: &str, front_only: bool) -> Result<u8> {
    let mut build = steps::command("cargo");
    build
        .current_dir(root)
        .env("LEPTOS_HASH_FILES", "true")
        .env("LEPTOS_SITE_ROOT", site_root)
        .args(["leptos", "build", "--release"]);
    if release.split {
        build.arg("--split");
    }
    if front_only {
        build.arg("--frontend-only");
    }
    match steps::run(&mut build, None)? {
        steps::Outcome::Stopped => Ok(130),
        outcome => Ok(outcome.code()),
    }
}

/// The release build's target folder: `CARGO_TARGET_DIR` from the root,
/// else `target`.
pub fn target_dir(root: &Path) -> PathBuf {
    env::var_os("CARGO_TARGET_DIR")
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| root.join("target"), |dir| root.join(dir))
}

/// The word `release-try`: the release built, its database copied where
/// the settings say, then the server until a TERM or an INT: its exit; 1
/// with no development database to copy, 2 on a wrong call or with no
/// release.
pub fn release_try(settings: &Settings, args: &[OsString]) -> Result<u8> {
    if args.len() != 1 {
        eprintln!("usage: cargo xtask release-try, from the project's root");
        return Ok(2);
    }
    let Some(release) = settings.release else {
        return Ok(words::missing("release-try", "release", "release"));
    };
    let root = match git::root_for("release-try") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    let database = root.join(TRY_DATABASE);
    if release.try_copies {
        let Some(development) = settings
            .prepare
            .map(|prepare| root.join(prepare.database))
            .filter(|development| development.is_file())
        else {
            eprintln!(
                "shared-ci release-try: no development database to copy (the settings' prepare)"
            );
            return Ok(1);
        };
        fs::create_dir_all(database.parent().context("the try's folder")?)
            .with_context(|| format!("{} not made", database.display()))?;
        prepare::database_copied(&development, &database)?;
    }
    let made = built(&root, &release, false)?;
    if made != 0 {
        eprintln!("shared-ci release-try: the release did not build ({made})");
        return Ok(made);
    }
    let server = target_dir(&root).join("release").join(release.binary);
    println!(
        "shared-ci release-try: http://localhost:{} until Ctrl-C",
        release.try_port
    );
    let mut start = steps::command(&server);
    start
        .current_dir(&root)
        .env("LEPTOS_SITE_ROOT", release.site_root)
        .env("PORT", release.try_port.to_string())
        .env("DATABASE_URL", format!("sqlite://{TRY_DATABASE}?mode=rwc"))
        .arg("start");
    match steps::run(&mut start, None)? {
        steps::Outcome::Stopped => Ok(130),
        outcome => Ok(outcome.code()),
    }
}

/// The kinds of `pkg/` files measured.
const KINDS: [&str; 3] = ["wasm", "js", "css"];

/// A `pkg/` file of the release front end: its path from the root, its
/// kind, its size raw and gzipped.
struct Sized {
    name: String,
    kind: &'static str,
    raw: u64,
    gzipped: usize,
}

/// The release front end's files measured, by name.
fn sizes(root: &Path, release: &Release) -> Result<Vec<Sized>> {
    let pkg = root.join(release.site_root).join("pkg");
    fs::read_dir(&pkg).with_context(|| format!("{} not read", pkg.display()))?;
    let mut files = Vec::new();
    // Its folders too: wasm-bindgen's snippets are under it.
    for (file, _) in lanes::files_under(&pkg, |_| true) {
        let Some(kind) = KINDS
            .into_iter()
            .find(|kind| file.extension().is_some_and(|ext| ext == *kind))
        else {
            continue;
        };
        files.push(Sized {
            name: file
                .strip_prefix(root)
                .unwrap_or(&file)
                .display()
                .to_string(),
            kind,
            raw: fs::metadata(&file)
                .with_context(|| format!("{} not read", file.display()))?
                .len(),
            gzipped: gzipped(&file)?,
        });
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(files)
}

/// What breaks the budget, a line each: a file over its kind's limit, and
/// a limit whose kind has no file, which would hold nothing.
fn over(budget: &[(&str, usize)], files: &[Sized]) -> Vec<String> {
    let mut broken = Vec::new();
    for &(kind, limit) in budget {
        let mut of_kind = files.iter().filter(|file| file.kind == kind).peekable();
        if of_kind.peek().is_none() {
            broken.push(format!("a limit for {kind}, and no {kind} file in pkg/"));
        }
        broken.extend(
            of_kind
                .filter(|file| file.gzipped > limit)
                .map(|file| format!("{}: {} gzip, over {limit}", file.name, file.gzipped)),
        );
    }
    broken
}

/// Whether the built front end keeps to the settings' budget, each break
/// said for `word`.
pub fn within_budget(root: &Path, release: &Release, word: &str) -> Result<bool> {
    if release.budget.is_empty() {
        return Ok(true);
    }
    Ok(kept_to(release, &sizes(root, release)?, word))
}

/// Whether the measured files keep to the budget, each break said.
fn kept_to(release: &Release, files: &[Sized], word: &str) -> bool {
    let broken = over(release.budget, files);
    for line in &broken {
        eprintln!("shared-ci {word}: {line} (the settings' release.budget)");
    }
    broken.is_empty()
}

/// The word `wasm-size`: the front end built, then a line a file; 1 where
/// one is over the budget or this checkout's watch loop runs, its build's
/// exit where it failed, 2 on a wrong
/// call or with no release.
pub fn wasm_size(settings: &Settings, args: &[OsString]) -> Result<u8> {
    if args.len() != 1 {
        eprintln!("{USAGE}");
        return Ok(2);
    }
    let Some(release) = settings.release else {
        return Ok(words::missing("wasm-size", "release", "release"));
    };
    let root = match git::root_for("wasm-size") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    if beside_the_loop(&root, "wasm-size") {
        return Ok(1);
    }
    let built = built(&root, &release, true)?;
    if built != 0 {
        eprintln!("shared-ci wasm-size: the release front end did not build ({built})");
        return Ok(built);
    }
    let files = sizes(&root, &release)?;
    for file in &files {
        println!(
            "{:<70} {:>9} raw {:>9} gzip",
            file.name, file.raw, file.gzipped
        );
    }
    Ok(u8::from(!kept_to(&release, &files, "wasm-size")))
}

/// A file's size gzipped at `-9`.
fn gzipped(file: &Path) -> Result<usize> {
    let out = steps::command("gzip")
        .arg("-9c")
        .arg(file)
        .stdin(Stdio::null())
        .output()
        .context("gzip did not start")?;
    anyhow::ensure!(out.status.success(), "gzip failed on {}", file.display());
    Ok(out.stdout.len())
}

#[cfg(test)]
mod tests {
    use super::WATCH_LOOP;

    /// grep reads the pattern as pgrep does, extended.
    #[test]
    fn a_watch_loop_is_known_by_its_command_line() {
        let found = |line: &str| {
            let mut echo = std::process::Command::new("printf")
                .arg(line)
                .stdout(std::process::Stdio::piped())
                .spawn()
                .expect("printf");
            let out = echo.stdout.take().expect("its output");
            let found = std::process::Command::new("grep")
                .args(["-qE", WATCH_LOOP])
                .stdin(out)
                .status()
                .expect("grep");
            echo.wait().expect("printf ended");
            found.success()
        };
        for line in [
            "/home/.cargo/bin/cargo-leptos leptos watch --split -- start",
            "cargo-leptos watch",
            "cargo leptos watch",
        ] {
            assert!(found(line), "{line}");
        }
        assert!(!found("cargo-leptos leptos build --release"));
    }
}
