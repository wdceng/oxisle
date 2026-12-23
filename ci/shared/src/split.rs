//! `split-names`: the split front end's names checked, before a deploy
//! from a new cargo-leptos: the same code built twice gives the same
//! names, and the main script (`<binary>.*.js`) names a `__wasm_split`
//! loader the build has. Two release builds of the front end into a
//! folder of their own, removed after; the build's `hash.txt` put back on
//! every way out; refused while this project's watch loop runs.

use std::{ffi::OsString, fs, path::Path};

use crate::{Settings, git, release, steps};

/// The check's own site folder, never the watch loop's or a deploy's.
const SITE: &str = "target/site-split-test";

/// The word: 0 the same names and the loader there, 1 where not or a
/// build failed, 2 on a wrong call or no split front end, 130 stopped.
pub fn word(settings: &Settings, rest: &[OsString]) -> u8 {
    if !rest.is_empty() {
        eprintln!("usage: cargo xtask split-names");
        return 2;
    }
    let Some(release) = settings.release.filter(|release| release.split) else {
        eprintln!("shared-ci split-names: no split front end in the settings (release.split)");
        return 2;
    };
    let root = match git::root_for("split-names") {
        Ok(root) => root,
        Err(code) => return code,
    };
    if watching(&root) {
        eprintln!(
            "shared-ci split-names: this project's watch loop runs: stop it first (the build shares its target)"
        );
        return 1;
    }
    let hash = release::target_dir(&root).join("release/hash.txt");
    let saved = fs::read(&hash).ok();
    let checked = check(&root, &release);
    let put_back = match &saved {
        Some(bytes) => fs::write(&hash, bytes)
            .map_err(|error| format!("{} not put back: {error}", hash.display())),
        // None before: the check's own names a folder now removed.
        None => {
            let _ = fs::remove_file(&hash);
            Ok(())
        }
    };
    let _ = fs::remove_dir_all(root.join(SITE));
    if let Err(why) = &put_back {
        eprintln!("shared-ci split-names: {why}");
    }
    match checked {
        Ok(_) if put_back.is_err() => 1,
        Ok(said) => {
            println!("shared-ci split-names: {said}");
            0
        }
        Err(Stop::Stopped) => 130,
        Err(Stop::Why(why)) => {
            eprintln!("shared-ci split-names: {why}");
            1
        }
    }
}

/// Why the check ended early.
enum Stop {
    Stopped,
    Why(String),
}

impl From<String> for Stop {
    fn from(why: String) -> Self {
        Self::Why(why)
    }
}

/// Whether a cargo-leptos watch loop runs in this checkout.
fn watching(root: &Path) -> bool {
    let Ok(found) = steps::command("pgrep")
        .args(["-f", "cargo-leptos watch|cargo leptos watch"])
        .output()
    else {
        return false;
    };
    let here = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    String::from_utf8_lossy(&found.stdout)
        .lines()
        .filter_map(|pid| pid.trim().parse::<u32>().ok())
        .any(|pid| steps::cwd_of(pid).is_some_and(|cwd| cwd.starts_with(&here)))
}

/// The two builds compared and the loader found: what was seen.
fn check(root: &Path, release: &crate::Release) -> Result<String, Stop> {
    let first = build(root, release)?;
    let second = build(root, release)?;
    if first != second {
        return Err(format!(
            "the names differ between two builds of the same code:\n{}",
            differences(&first, &second)
        )
        .into());
    }
    let prefix = format!("{}.", release.binary);
    let main = first
        .iter()
        .find(|name| name.starts_with(&prefix) && name.ends_with(".js"))
        .ok_or_else(|| format!("no {}.*.js in the build", release.binary))?;
    let script = fs::read_to_string(root.join(SITE).join("pkg").join(main))
        .map_err(|error| format!("{main}: {error}"))?;
    let loader =
        loader_named(&script).ok_or_else(|| format!("{main} names no __wasm_split loader"))?;
    if !first.contains(&loader) {
        return Err(format!("{main} names {loader}, which the build has not").into());
    }
    Ok(format!(
        "the same names twice ({} files), {main} names {loader}, which is there",
        first.len()
    ))
}

/// One front-end release build into the check's folder, its `pkg/` names
/// sorted.
fn build(root: &Path, release: &crate::Release) -> Result<Vec<String>, Stop> {
    // A clean folder a build, so no name lingers from the one before.
    let _ = fs::remove_dir_all(root.join(SITE));
    match release::built_into(root, release, SITE, true) {
        Ok(0) => {}
        Ok(130) => return Err(Stop::Stopped),
        Ok(code) => return Err(format!("the front end did not build ({code})").into()),
        Err(error) => return Err(format!("{error:#}").into()),
    }
    let pkg = root.join(SITE).join("pkg");
    let mut names = fs::read_dir(&pkg)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| format!("{}: {error}", pkg.display()))?;
    names.sort();
    Ok(names)
}

/// The first `__wasm_split.<name>.js` the main script names.
fn loader_named(script: &str) -> Option<String> {
    let start = script.find("__wasm_split.")?;
    let rest = &script[start..];
    let end = rest.find(".js")?;
    let name = &rest[..end + 3];
    name["__wasm_split.".len()..end]
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        .then(|| name.to_owned())
}

/// The names one build has and the other not, a line each.
fn differences(first: &[String], second: &[String]) -> String {
    let only = |a: &[String], b: &[String], mark: &str| {
        a.iter()
            .filter(|name| !b.contains(name))
            .map(|name| format!("{mark} {name}"))
            .collect::<Vec<_>>()
    };
    [only(first, second, "<"), only(second, first, ">")]
        .concat()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::{differences, loader_named};

    #[test]
    fn the_loader_is_read_from_the_main_script() {
        let script = "import x from './__wasm_split.a1B_-9.js';";
        assert_eq!(
            loader_named(script).as_deref(),
            Some("__wasm_split.a1B_-9.js")
        );
        assert_eq!(loader_named("nothing here"), None);
        assert_eq!(loader_named("__wasm_split.a b.js"), None);
    }

    #[test]
    fn each_side_names_what_the_other_lacks() {
        let first = vec!["a".to_owned(), "b".to_owned()];
        let second = vec!["b".to_owned(), "c".to_owned()];
        assert_eq!(differences(&first, &second), "< a\n> c");
    }
}
