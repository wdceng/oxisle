//! `bundle android [--symbols]`: the Play bundle built for both phone
//! architectures (the SDK and NDK the lanes use, JAVA_HOME or the
//! settings' Java), then checked before its upload: signed, and every
//! library it ships stripped. With `--symbols` the libraries keep their
//! line tables for Gradle to carry beside them, and the bundle must hold a
//! `.dbg` for each architecture (Play warns at the upload without them).

use std::{ffi::OsString, fs, path::Path, process::Stdio};

use crate::{
    Settings,
    app_for::{self, Failed},
    git, lanes, steps, words,
};

/// The bundle Gradle writes, under the app's folder.
const BUNDLE: &str =
    "gen/android/app/build/outputs/bundle/universalRelease/app-universal-release.aab";

/// The phones' two architectures, as the bundle names them.
const ARCHITECTURES: [&str; 2] = ["arm64-v8a", "armeabi-v7a"];

const USAGE: &str = "usage: cargo xtask bundle android [--symbols]";

/// The word: 0 built and checked, 1 where the build or a check failed, 2
/// on a wrong call or no app, 130 stopped.
pub fn word(settings: &Settings, rest: &[OsString]) -> u8 {
    let words: Vec<&str> = rest.iter().filter_map(|word| word.to_str()).collect();
    let symbols = match words.as_slice() {
        ["android"] => false,
        ["android", "--symbols"] => true,
        _ => {
            eprintln!("{USAGE}");
            return 2;
        }
    };
    let (Some(folder), Some(tauri)) = (settings.app, settings.tauri) else {
        return words::missing("bundle", "Tauri app", "app, tauri");
    };
    let root = match git::root_for("bundle") {
        Ok(root) => root,
        Err(code) => return code,
    };
    let here = root.join(folder);
    let ndk = match lanes::android_ndk() {
        Ok(ndk) => ndk,
        Err(why) => {
            eprintln!("shared-ci bundle: no NDK: {why}");
            return 1;
        }
    };
    let java = app_for::java_home(tauri.java);
    let mut build = app_for::cargo_tauri(
        &here,
        &[
            "android", "build", "--aab", "--target", "aarch64", "--target", "armv7",
        ],
    );
    build
        .env("ANDROID_HOME", lanes::android_sdk())
        .env("NDK_HOME", ndk)
        .env("JAVA_HOME", java);
    if symbols {
        build
            .env("CARGO_PROFILE_RELEASE_STRIP", "false")
            .env("CARGO_PROFILE_RELEASE_DEBUG", "line-tables-only");
    }
    eprintln!("== building the Play bundle");
    let log = here.join("target/bundle-android.log");
    if let Err(error) = fs::create_dir_all(here.join("target")) {
        eprintln!(
            "shared-ci bundle: {}: {error}",
            here.join("target").display()
        );
        return 1;
    }
    if let Err(error) = steps::watch_signals() {
        eprintln!("shared-ci bundle: {error:#}");
        return 1;
    }
    // Built and checked in the app builds' turn: a lane's build writes the
    // same folders.
    let bundle = here.join(BUNDLE);
    let done = lanes::in_build_turn(&root, || {
        // The last build's bundle gone first, so no check passes on it.
        if let Err(error) = fs::remove_file(&bundle)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            return Err(format!("{}: {error}", bundle.display()));
        }
        app_for::built(&log, &mut build).map_err(Failed::said)?;
        if !bundle.is_file() {
            return Err(format!("the build wrote no {}", bundle.display()));
        }
        checked(&bundle, symbols)
    });
    words::ended(
        "bundle",
        done.map(|said| {
            println!("shared-ci bundle: {said}");
            0
        }),
    )
}

/// The bundle signed, its libraries stripped, and with `symbols` a `.dbg`
/// for each architecture: what was found.
fn checked(bundle: &Path, symbols: bool) -> Result<String, String> {
    let at = bundle.display().to_string();
    let listing = steps::must(steps::command("unzip").args(["-l", &at]))?;
    let names = names(&listing);
    if symbols {
        symbols_there(&names)?;
    }
    let signed = steps::must(steps::command("jarsigner").args(["-verify", &at]))?;
    if !signed.contains("jar verified.") {
        return Err(format!("{at} is not signed (jarsigner -verify)"));
    }
    let libraries: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| name.starts_with("base/lib/") && name.ends_with(".so"))
        .collect();
    if libraries.is_empty() {
        return Err(format!("no library under base/lib/ in {at}"));
    }
    for library in &libraries {
        stripped(library, &kind(&at, library)?)?;
    }
    Ok(format!(
        "{at}: signed, its {} libraries stripped{}",
        libraries.len(),
        if symbols {
            ", the symbols for both architectures"
        } else {
            ""
        }
    ))
}

/// The entries' names in `unzip -l`'s listing: each line's last word
/// below the header's dashes, up to the closing dashes.
fn names(listing: &str) -> Vec<&str> {
    listing
        .lines()
        .skip_while(|line| !line.trim_start().starts_with("---"))
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with("---"))
        .filter_map(|line| line.split_whitespace().nth(3))
        .collect()
}

/// A `.dbg` of the symbols for each architecture among the entries.
fn symbols_there(names: &[&str]) -> Result<(), String> {
    let missing: Vec<&str> = ARCHITECTURES
        .into_iter()
        .filter(|architecture| {
            !names.iter().any(|name| {
                name.contains("debugsymbols")
                    && name.contains(&format!("/{architecture}/"))
                    && name.ends_with(".dbg")
            })
        })
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "no symbols for {} in the bundle (built with --symbols, and Gradle's debugSymbolLevel set?)",
            missing.join(", ")
        ))
    }
}

/// `file`'s word for a library in the bundle, read from a copy: `file`
/// reads a pipe's start alone and so never sees its section headers.
fn kind(bundle: &str, library: &str) -> Result<String, String> {
    let out = steps::command("unzip")
        .args(["-p", bundle, library])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("unzip: {error}"))?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(format!("{library} not read from {bundle}"));
    }
    let copy = std::env::temp_dir().join(format!("shared-ci-bundle-{}.so", std::process::id()));
    fs::write(&copy, &out.stdout).map_err(|error| format!("{}: {error}", copy.display()))?;
    let kind = steps::must(steps::command("file").arg("-b").arg(&copy));
    let _ = fs::remove_file(&copy);
    kind
}

/// A library's `file` line ends in `, stripped`, else refused.
fn stripped(library: &str, line: &str) -> Result<(), String> {
    if line.trim_end().ends_with(", stripped") {
        Ok(())
    } else {
        Err(format!("{library} is not stripped: {}", line.trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = "Archive:  app.aab
  Length      Date    Time    Name
---------  ---------- -----   ----
      120  01-01-1981 01:01   base/manifest/AndroidManifest.xml
  9000000  01-01-1981 01:01   base/lib/arm64-v8a/libapp_lib.so
  7000000  01-01-1981 01:01   base/lib/armeabi-v7a/libapp_lib.so
       42  01-01-1981 01:01   BUNDLE-METADATA/com.android.tools.build.debugsymbols/arm64-v8a/libapp_lib.so.dbg
---------                     -------
 16000162                     4 files
";

    #[test]
    fn the_listings_names_are_read_between_its_dashes() {
        assert_eq!(
            names(LISTING),
            [
                "base/manifest/AndroidManifest.xml",
                "base/lib/arm64-v8a/libapp_lib.so",
                "base/lib/armeabi-v7a/libapp_lib.so",
                "BUNDLE-METADATA/com.android.tools.build.debugsymbols/arm64-v8a/libapp_lib.so.dbg",
            ]
        );
    }

    #[test]
    fn both_architectures_symbols_are_needed() {
        let why = symbols_there(&names(LISTING)).err().unwrap_or_default();
        assert!(why.contains("no symbols for armeabi-v7a"), "{why}");
        let both = [
            "x/debugsymbols/arm64-v8a/libapp_lib.so.dbg",
            "x/debugsymbols/armeabi-v7a/libapp_lib.so.dbg",
        ];
        assert_eq!(symbols_there(&both), Ok(()));
    }

    #[test]
    fn a_library_not_stripped_is_refused() {
        let lib = "base/lib/arm64-v8a/libapp_lib.so";
        assert_eq!(
            stripped(lib, "ELF 64-bit LSB shared object, ARM aarch64, stripped\n"),
            Ok(())
        );
        assert!(
            stripped(
                lib,
                "ELF 64-bit LSB shared object, ARM aarch64, not stripped"
            )
            .is_err()
        );
    }
}
