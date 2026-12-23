//! The release build, as a deploy builds it, from the project's root:
//! `wasm-size`, each of its `pkg/` files' size, raw and gzipped (`gzip
//! -9`), and `release-try`, the release server started beside the watch
//! loop, on its own port, site folder and database.

use std::{
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result};

use crate::{Release, Settings, git, prepare, steps};

const USAGE: &str = "usage: cargo xtask wasm-size, from the project's root";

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
        eprintln!("shared-ci release-try: no release in the settings (release)");
        return Ok(2);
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

/// The word `wasm-size`: the front end built, then a line a file; its
/// build's exit where it failed, 2 on a wrong call or with no release.
pub fn wasm_size(settings: &Settings, args: &[OsString]) -> Result<u8> {
    if args.len() != 1 {
        eprintln!("{USAGE}");
        return Ok(2);
    }
    let Some(release) = settings.release else {
        eprintln!("shared-ci wasm-size: no release front end in the settings (release)");
        return Ok(2);
    };
    let root = match git::root_for("wasm-size") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    let built = built(&root, &release, true)?;
    if built != 0 {
        eprintln!("shared-ci wasm-size: the release front end did not build ({built})");
        return Ok(built);
    }
    let pkg = root.join(release.site_root).join("pkg");
    let mut files: Vec<_> = fs::read_dir(&pkg)
        .with_context(|| format!("{} not read", pkg.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext == "wasm" || ext == "js" || ext == "css")
        })
        .collect();
    files.sort();
    for file in files {
        let raw = fs::metadata(&file)
            .with_context(|| format!("{} not read", file.display()))?
            .len();
        let gzipped = gzipped(&file)?;
        let name = file.strip_prefix(&root).unwrap_or(&file).display();
        println!("{name:<70} {raw:>9} raw {gzipped:>9} gzip");
    }
    Ok(0)
}

/// A file's size gzipped at `-9`.
fn gzipped(file: &Path) -> Result<usize> {
    let out = Command::new("gzip")
        .arg("-9c")
        .arg(file)
        .stdin(Stdio::null())
        .output()
        .context("gzip did not start")?;
    anyhow::ensure!(out.status.success(), "gzip failed on {}", file.display());
    Ok(out.stdout.len())
}
