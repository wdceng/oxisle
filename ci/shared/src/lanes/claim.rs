//! A device's one claim on this Mac, or its Safari's, across every repo: a
//! lock file a device in the user's fixed folder
//! (`~/Library/Caches/shared-ci/devices/<kind>-<name>.lock`, never
//! `$TMPDIR`, which differs between shells), held while a lane or the
//! pictures use the device, freed by the kernel however the run ends. In
//! it the holder's process id, its repo and what uses the device, so
//! another run says whose. Taken with the locks of `running`.

use std::{
    fs::File,
    path::{Path, PathBuf},
};

use crate::{
    log,
    running::{self, Refused},
};

use super::table::{Given, set};

/// The claims' folder, under the user's home.
const FOLDER: &str = "Library/Caches/shared-ci/devices";
/// The variable that names another folder, for the tests.
const FOLDER_VARIABLE: &str = "SHARED_CI_DEVICES_DIR";

/// A device claimed, let go when dropped: its lock, and an emulator's port's.
#[derive(Debug)]
pub(crate) struct Claim {
    _files: Vec<File>,
}

/// A device's name made a file's: "iPad Pro 13-inch (M5)" is
/// ipad-pro-13-inch-m5.
pub(crate) fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_owned()
}

/// The claim's locks in the order they are taken, each its file's name (the
/// device's kind and its name) and its name as said: an emulator's console
/// port too, which two projects' AVDs may share.
fn locks(device: &Given) -> Vec<(String, String)> {
    match device {
        Given::Simulator(name) => vec![(format!("simulator-{}", slug(name)), name.clone())],
        Given::Emulator { avd, port } => vec![
            (format!("emulator-{}", slug(avd)), avd.clone()),
            (format!("emulator-port-{port}"), format!("emulator-{port}")),
        ],
    }
}

/// The holder's words: the repo's root and what uses the device.
pub(crate) fn holder(root: &Path, user: &str) -> String {
    format!("{} {user}", root.display())
}

/// Whose a claim or a turn is, from its file: `<repo> <user> (pid <pid>)`.
pub(crate) fn whose(said: &str) -> String {
    let (pid, words) = said.split_once('\n').unwrap_or((said, ""));
    let words = words.trim();
    let pid = pid.trim();
    match (words.is_empty(), pid.is_empty()) {
        (_, true) => "another run".to_owned(),
        (true, false) => format!("pid {pid}"),
        (false, false) => format!("{words} (pid {pid})"),
    }
}

/// The claims' folder: SHARED_CI_DEVICES_DIR's, else the user's own.
fn folder() -> Result<PathBuf, String> {
    cache_folder(FOLDER, FOLDER_VARIABLE)
}

/// One of shared CI's folders a Mac, every repo's: `variable`'s where set
/// (the tests'), else `sub` under the user's home.
pub(crate) fn cache_folder(sub: &str, variable: &str) -> Result<PathBuf, String> {
    match set(variable) {
        Some(folder) => Ok(PathBuf::from(folder)),
        None => log::home()
            .map(|home| home.join(sub))
            .map_err(|error| format!("no folder {sub}: {error:#}")),
    }
}

/// The lock of the Mac's one app `app` (Safari), which a lane drives and
/// quits: its file's name and its name as said.
fn app_lock(app: &str) -> [(String, String); 1] {
    [(format!("mac-{}", slug(app)), format!("this Mac's {app}"))]
}

/// `device` claimed for this run, waited for while another holds it (said
/// once, with whose); `STOPPED` where a stop comes first.
pub(crate) fn wait(device: &Given, holder: &str) -> Result<Claim, String> {
    wait_on(&locks(device), holder)
}

/// `wait` for the Mac's app `app`.
pub(crate) fn wait_for_app(app: &str, holder: &str) -> Result<Claim, String> {
    wait_on(&app_lock(app), holder)
}

fn wait_on(locks: &[(String, String)], holder: &str) -> Result<Claim, String> {
    let folder = folder()?;
    let files = locks
        .iter()
        .map(|(name, shown)| {
            running::turn_in(&folder, "", name, std::process::id(), holder, |said| {
                eprintln!("waiting for {shown}, held by {}", whose(said));
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(Claim { _files: files })
}

/// `device` claimed for this run; where another holds it, `held by
/// <whose>`.
pub(crate) fn take(device: &Given, holder: &str) -> Result<Claim, String> {
    take_on(&locks(device), holder)
}

/// `take` of the Mac's app `app`.
pub(crate) fn take_app(app: &str, holder: &str) -> Result<Claim, String> {
    take_on(&app_lock(app), holder)
}

fn take_on(locks: &[(String, String)], holder: &str) -> Result<Claim, String> {
    let folder = folder()?;
    let files = locks
        .iter()
        .map(|(name, _)| running::take_in(&folder, "", name, std::process::id(), holder))
        .collect::<Result<_, _>>()
        .map_err(|refused| match refused {
            Refused::Held(said) => format!("held by {}", whose(&said)),
            Refused::Failed(error) => error,
        })?;
    Ok(Claim { _files: files })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_devices_name_is_made_a_files() {
        assert_eq!(slug("iPad Pro 13-inch (M5)"), "ipad-pro-13-inch-m5");
        assert_eq!(slug("iPhone 18 Pro"), "iphone-18-pro");
        assert_eq!(slug("android-phone-full"), "android-phone-full");
        let files =
            |device| -> Vec<String> { locks(&device).into_iter().map(|(file, _)| file).collect() };
        assert_eq!(
            files(Given::Simulator("iPhone 18 Pro Max".to_owned())),
            ["simulator-iphone-18-pro-max"]
        );
        assert_eq!(
            files(Given::Emulator {
                avd: "android_phone".to_owned(),
                port: 5568
            }),
            ["emulator-android-phone", "emulator-port-5568"]
        );
    }

    #[test]
    fn a_claim_says_whose_it_is() {
        assert_eq!(
            whose("42\n/a/repo app-android-17\n"),
            "/a/repo app-android-17 (pid 42)"
        );
        assert_eq!(whose("42\n"), "pid 42");
        assert_eq!(whose(""), "another run");
    }
}
