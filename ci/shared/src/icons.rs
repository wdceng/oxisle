//! `icons [<kind>…]`: the app's icons drawn again by Tauri's icon tool,
//! each kind from its own drawing in `<app>/icons/source/`, run into
//! `<app>/target/<kind>-icons` (never in place: the tool writes into
//! `icons/` and `gen/` itself), and only its own files copied out: the
//! desktops' five into `icons/`, the Mac's `icon.icns` there too, the
//! iPhone's into the Xcode asset catalogue, then without an alpha channel
//! (`opaque`), Android's mipmaps into its resources. With no kind, every
//! kind whose drawing is there.

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};

use crate::{Settings, git, opaque, prepare::copied, steps};

const USAGE: &str =
    "usage: cargo xtask icons [desktop|mac|phones|android]…, from the project's root";

/// A set of icons, from one drawing.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Desktop,
    Mac,
    Phones,
    Android,
}

/// Each kind, its word and its drawing in `<app>/icons/source/`.
const KINDS: [(Kind, &str, &str); 4] = [
    (Kind::Desktop, "desktop", "app.svg"),
    (Kind::Mac, "mac", "macos.svg"),
    (Kind::Phones, "phones", "phones.svg"),
    (Kind::Android, "android", "android.svg"),
];

/// The desktops' files the two builds read, beside `icon.icns`.
const DESKTOP: [&str; 5] = [
    "32x32.png",
    "128x128.png",
    "128x128@2x.png",
    "icon.ico",
    "icon.png",
];

/// The iPhone's and iPad's icons, in the app's folder.
const IOS: &str = "gen/apple/Assets.xcassets/AppIcon.appiconset";

/// Android's resources, a `mipmap-*` folder a density, in the app's folder.
const ANDROID: &str = "gen/android/app/src/main/res";

/// The word: 0 with every kind drawn, the tool's exit where it failed, 1
/// on a missing drawing or project, 2 on a wrong call or with no app.
pub fn icons(settings: &Settings, args: &[OsString]) -> Result<u8> {
    let mut named = Vec::new();
    for arg in args.iter().skip(1) {
        let Some(kind) = arg
            .to_str()
            .and_then(|arg| KINDS.iter().find(|(_, word, _)| *word == arg))
        else {
            eprintln!("{USAGE}");
            return Ok(2);
        };
        named.push(*kind);
    }
    let Some(app) = settings.app else {
        eprintln!("shared-ci icons: no app in the settings (app)");
        return Ok(2);
    };
    let root = match git::root_for("icons") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    let folder = root.join(app);
    let source = folder.join("icons/source");
    let kinds: Vec<(Kind, &str, &str)> = if named.is_empty() {
        KINDS
            .into_iter()
            .filter(|(_, _, drawing)| source.join(drawing).is_file())
            .collect()
    } else {
        named
    };
    if kinds.is_empty() {
        eprintln!("shared-ci icons: no drawing in {app}/icons/source");
        return Ok(1);
    }
    for (each, kind, drawing) in kinds {
        let drawn = source.join(drawing);
        if !drawn.is_file() {
            eprintln!("shared-ci icons: {kind}: no {app}/icons/source/{drawing}");
            return Ok(1);
        }
        let out = folder.join("target").join(format!("{kind}-icons"));
        if out.exists() {
            fs::remove_dir_all(&out).with_context(|| format!("{} not removed", out.display()))?;
        }
        let mut tool = steps::command("cargo");
        tool.current_dir(&folder)
            .args(["tauri", "icon"])
            .arg(&drawn)
            .arg("-o")
            .arg(&out);
        let code = match steps::run(&mut tool, None)? {
            steps::Outcome::Stopped => 130,
            outcome => outcome.code(),
        };
        if code != 0 {
            eprintln!("shared-ci icons: {kind}: Tauri's icon tool failed ({code})");
            return Ok(code);
        }
        let Some(files) = copied_out(each, &out, &folder)? else {
            return Ok(1);
        };
        println!("shared-ci icons: {kind}: {files} files from {drawing}");
    }
    Ok(0)
}

/// A kind's own files copied from the tool's folder: their count; `None`
/// where the project it goes into is missing.
fn copied_out(kind: Kind, out: &Path, folder: &Path) -> Result<Option<usize>> {
    match kind {
        Kind::Desktop | Kind::Mac => {
            let icons = folder.join("icons");
            fs::create_dir_all(&icons).with_context(|| format!("{} not made", icons.display()))?;
            let names: &[&str] = if matches!(kind, Kind::Mac) {
                &["icon.icns"]
            } else {
                &DESKTOP
            };
            for name in names {
                copied(&out.join(name), &icons.join(name))?;
            }
            Ok(Some(names.len()))
        }
        Kind::Phones => {
            let Some(into) = project(folder, IOS, "cargo tauri ios init") else {
                return Ok(None);
            };
            let pngs = pngs(&out.join("ios"))?;
            for png in &pngs {
                let to = into.join(png.file_name().context("an icon's name")?);
                copied(png, &to)?;
                if opaque::word(&[to.into_os_string()]) != 0 {
                    return Ok(None);
                }
            }
            Ok(Some(pngs.len()))
        }
        Kind::Android => {
            let Some(into) = project(folder, ANDROID, "cargo tauri android init") else {
                return Ok(None);
            };
            let android = out.join("android");
            let mut files = 0;
            for entry in
                fs::read_dir(&android).with_context(|| format!("{} not read", android.display()))?
            {
                let entry = entry.with_context(|| format!("{} not read", android.display()))?;
                let name = entry.file_name();
                if !name.to_string_lossy().starts_with("mipmap-") || !entry.path().is_dir() {
                    continue;
                }
                let density = into.join(&name);
                fs::create_dir_all(&density)
                    .with_context(|| format!("{} not made", density.display()))?;
                for png in pngs(&entry.path())? {
                    copied(
                        &png,
                        &density.join(png.file_name().context("an icon's name")?),
                    )?;
                    files += 1;
                }
            }
            Ok(Some(files))
        }
    }
}

/// The generated project's folder, or `None` with why.
fn project(folder: &Path, path: &str, made_by: &str) -> Option<PathBuf> {
    let into = folder.join(path);
    if into.is_dir() {
        Some(into)
    } else {
        eprintln!("shared-ci icons: no {path} in the app's folder ({made_by})");
        None
    }
}

/// A folder's PNGs, by name.
fn pngs(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .with_context(|| format!("{} not read", folder.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
        .collect();
    found.sort();
    Ok(found)
}
