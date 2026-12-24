//! `prepare`: the queries' cache, `.sqlx/`, rewritten from the migrated
//! schema, from the project's repo, by the xtask its working tree pins.
//!
//! Never against the development database itself: a copy of it in a
//! scratch folder under `$TMPDIR`, with its `-wal` and `-shm`, since
//! a migration just applied can sit in the WAL alone and a copy without it
//! empties `.sqlx/` (2026-11-27). Refused (exit 1, one line why, nothing
//! prepared) where the settings have no `prepare`, there is no database, or
//! the copy lacks a migration of the folder's. Then `cargo sqlx prepare` over every
//! crate's targets, `SQLX_OFFLINE=false` and `DATABASE_URL` on its one
//! command, built in the check folder; the copy removed on every way out.
//! Exits 2 on a wrong call, 130 stopped.

use std::{
    ffi::OsString,
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};

use crate::{
    Settings, git,
    steps::{self, Outcome},
    words,
};

/// The word `prepare`.
pub fn prepare(settings: &Settings, args: &[OsString]) -> Result<u8> {
    if args.len() != 1 {
        eprintln!("usage: cargo xtask prepare, from the project's repo");
        return Ok(2);
    }
    let root = match git::root_for("prepare") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    let Some(prepare) = settings.prepare else {
        return Ok(words::missing("prepare", "prepare", "prepare"));
    };
    let database = root.join(prepare.database);
    if !database.is_file() {
        return Ok(refused(&format!(
            "no {}: start the app once, or cargo loco db migrate",
            prepare.database
        )));
    }

    let scratch = Scratch::made(
        std::env::temp_dir().join(format!("shared-ci-prepare-{}", std::process::id())),
    )?;
    let name = database.file_name().context("the database has no name")?;
    let copy = scratch.0.join(name);
    database_copied(&database, &copy)?;

    // A stop during the copy or the read is a stop, never a refusal.
    if steps::stopped() {
        return Ok(130);
    }
    let wanted = migrations(&root.join(prepare.migrations));
    let Some(newest) = wanted.last() else {
        return Ok(refused(&format!("no migration in {}", prepare.migrations)));
    };
    let applied = applied_migrations(&copy);
    if steps::stopped() {
        return Ok(130);
    }
    // Every one, not the newest alone: an older one a merge brought in can
    // still wait.
    let missing: Vec<&str> = wanted
        .iter()
        .filter(|name| !applied.contains(name))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        return Ok(refused(&format!(
            "the copy lacks {} of {}: apply them first (a start, or cargo loco db migrate)",
            missing.join(", "),
            prepare.migrations
        )));
    }

    let url = format!("sqlite://{}", copy.display());
    let outcome = steps::run(
        steps::command("cargo")
            .args([
                "sqlx",
                "prepare",
                "--workspace",
                "--",
                "--workspace",
                "--all-targets",
            ])
            .current_dir(&root)
            .env("SQLX_OFFLINE", "false")
            .env("DATABASE_URL", url)
            .env("CARGO_TARGET_DIR", root.join(settings.check_target)),
        None,
    )?;
    match outcome {
        Outcome::Stopped => Ok(130),
        Outcome::Exited(status) if status.success() => {
            println!(
                "shared-ci prepare: .sqlx/ rewritten from {} at {newest}",
                prepare.database
            );
            Ok(0)
        }
        _ => {
            eprintln!(
                "shared-ci prepare: the prepare failed; git checkout -- .sqlx puts the cache back"
            );
            Ok(1)
        }
    }
}

/// Nothing prepared: the one line why, exit 1.
fn refused(why: &str) -> u8 {
    eprintln!("shared-ci prepare: nothing prepared: {why}");
    1
}

/// The scratch folder, this user's alone, removed on every way out.
struct Scratch(PathBuf);

impl Scratch {
    /// Made new, never one already there (another user's in a shared /tmp).
    fn made(path: PathBuf) -> Result<Self> {
        let _ = fs::remove_dir_all(&path);
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .with_context(|| format!("{} not made", path.display()))?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A SQLite database copied with its `-wal` and `-shm`, where they are: a
/// migration just applied can sit in the WAL alone; a stale side of an
/// earlier copy removed.
pub(crate) fn database_copied(database: &Path, copy: &Path) -> Result<()> {
    copied(database, copy)?;
    for side in ["-wal", "-shm"] {
        let from = with_suffix(database, side);
        let to = with_suffix(copy, side);
        if from.is_file() {
            copied(&from, &to)?;
        } else if to.exists() {
            fs::remove_file(&to).with_context(|| format!("{} not removed", to.display()))?;
        }
    }
    Ok(())
}

/// `from` copied to `to`.
pub(crate) fn copied(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to)
        .map(|_| ())
        .with_context(|| format!("{} not copied", from.display()))
}

/// The path with `suffix` after its file name (`app.sqlite-wal`).
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// The migrations in `folder`, by their files' names in byte order
/// (`m<digit>….rs`, without `.rs`), the newest last.
fn migrations(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            let stem = name.strip_suffix(".rs")?;
            let is_migration = stem
                .strip_prefix('m')
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
            (is_migration && entry.path().is_file()).then(|| stem.to_owned())
        })
        .collect();
    names.sort();
    names
}

/// The migrations the copy has applied; none where none is read.
fn applied_migrations(copy: &Path) -> Vec<String> {
    steps::command("sqlite3")
        .arg(copy)
        .arg("SELECT version FROM seaql_migrations")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|line| line.trim().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_migrations_are_by_name_and_only_migrations() {
        let folder = std::env::temp_dir().join(format!("prepare-test-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("folder");
        for name in [
            "lib.rs",
            "m20260101_000001_users.rs",
            "m20261201_000002_orders.rs",
            "main.rs",
            "mod.rs",
        ] {
            fs::write(folder.join(name), "").expect("file");
        }
        fs::create_dir_all(folder.join("m20991231_000009_folder.rs")).expect("dir");
        assert_eq!(
            migrations(&folder),
            ["m20260101_000001_users", "m20261201_000002_orders"]
        );
        fs::remove_dir_all(&folder).expect("removed");
        assert!(migrations(&folder).is_empty());
    }
}
