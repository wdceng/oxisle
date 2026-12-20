//! `watcher install|remove`: the watcher's launchd job on this Mac, the
//! run Mac. `install` fills shared CI's own plist (`src/watch.plist`) with the settings' name, run_repo and main, writes it to
//! `~/Library/LaunchAgents/local.<name>.ci-watch.plist`, and loads it in
//! place of any loaded before; `remove` unloads it and deletes the file.

use std::{
    ffi::OsString,
    fs,
    path::PathBuf,
    process::{Command, Stdio},
};

use anyhow::{Context, Result};

use crate::{Settings, steps};

const USAGE: &str = "usage: cargo xtask watcher install|remove";

/// The plist every project's watcher runs from.
const TEMPLATE: &str = include_str!("watch.plist");

/// The word: 0 done, 1 where launchd refused, 2 on a wrong call.
pub fn watcher(settings: &Settings, args: &[OsString]) -> Result<u8> {
    let install = match args.get(1).and_then(|arg| arg.to_str()) {
        Some("install") if args.len() == 2 => true,
        Some("remove") if args.len() == 2 => false,
        _ => {
            eprintln!("{USAGE}");
            return Ok(2);
        }
    };
    let home = std::env::var_os("HOME").context("no HOME")?;
    let label = format!("local.{}.ci-watch", settings.name);
    let plist = PathBuf::from(home)
        .join("Library/LaunchAgents")
        .join(format!("{label}.plist"));
    let uid = String::from_utf8(
        Command::new("id")
            .arg("-u")
            .output()
            .context("id did not start")?
            .stdout,
    )
    .context("id's answer")?;
    let domain = format!("gui/{}", uid.trim());
    // Not loaded is no failure: install loads it afresh, remove is done.
    let _ = launchctl(&["bootout", &format!("{domain}/{label}")]);
    if !install {
        if plist.exists() {
            fs::remove_file(&plist).with_context(|| format!("{} not removed", plist.display()))?;
        }
        println!("shared-ci watcher: {label} removed");
        return Ok(0);
    }
    fs::create_dir_all(plist.parent().context("the LaunchAgents folder")?)
        .with_context(|| format!("{} not made", plist.display()))?;
    fs::write(&plist, filled(settings))
        .with_context(|| format!("{} not written", plist.display()))?;
    let plist_path = plist.display().to_string();
    if !launchctl(&["bootstrap", &domain, &plist_path])? {
        eprintln!("shared-ci watcher: launchd refused {plist_path}");
        return Ok(1);
    }
    println!(
        "shared-ci watcher: {label} every 2 minutes in ~/{}, its log /tmp/{}-ci-watch.log",
        settings.run_repo, settings.name
    );
    Ok(0)
}

/// The template with the project's own words.
fn filled(settings: &Settings) -> String {
    TEMPLATE
        .replace("RUN_REPO", settings.run_repo)
        .replace("NAME", settings.name)
        .replace("MAIN", settings.main)
}

/// launchctl with `args`: whether it succeeded.
fn launchctl(args: &[&str]) -> Result<bool> {
    let status = steps::command("launchctl")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("launchctl did not start")?;
    Ok(status.success())
}
