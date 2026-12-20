//! This Mac's own app at two window sizes, tauri.conf.json's own and its
//! smallest (`minWidth`, `minHeight`): built once a size in the build's
//! turn, the window given whole in a config of its own, since a merged
//! config replaces a list rather than merging into it; opened, the site
//! waited for in WebKit's log as on a Simulator, the window alone
//! photographed (no shadow), quit. `macos-<width>x<height>.png`, in points.

use std::{
    fs,
    os::unix::process::CommandExt,
    process::{Child, Stdio},
};

use serde_json::{Value, json};

use crate::{
    app_for::{self, Config, Made},
    lanes, steps,
};

use super::{Run, conf_text, ios::site_on_webkit};

/// A window's size of tauri.conf.json's, whole points as the projects'
/// own scripts cut them.
fn points(window: &Value, key: &str) -> Result<i64, String> {
    window
        .get(key)
        .and_then(Value::as_f64)
        .filter(|points| (1.0..=100_000.0).contains(points))
        .map(|points| points.trunc() as i64)
        .ok_or_else(|| format!("tauri.conf.json: no window {key}"))
}

/// The Mac's app as tauri.conf.json gives it: its binary, its first window
/// and that window's two sizes, its own and its smallest.
pub(super) struct MacApp {
    binary: String,
    window: Value,
    sizes: [(i64, i64); 2],
}

impl MacApp {
    /// Read from tauri.conf.json, each gap said.
    pub(super) fn of(conf: &Value) -> Result<Self, String> {
        let window = conf
            .pointer("/app/windows/0")
            .ok_or("tauri.conf.json: no window")?;
        Ok(Self {
            binary: conf_text(conf, "mainBinaryName")?,
            sizes: [
                (points(window, "width")?, points(window, "height")?),
                (points(window, "minWidth")?, points(window, "minHeight")?),
            ],
            window: window.clone(),
        })
    }
}

/// The run's config (`given`, app-for's) with tauri.conf.json's window alone
/// in it, at `width` by `height`.
fn sized(given: Value, window: &Value, width: i64, height: i64) -> Result<Value, String> {
    let mut merged = given;
    let mut window = window.clone();
    window["width"] = width.into();
    window["height"] = height.into();
    let app = merged
        .as_object_mut()
        .ok_or("app-for's config is no object")?
        .entry("app")
        .or_insert_with(|| json!({}));
    app.as_object_mut()
        .ok_or("app-for's config: its app is no object")?
        .insert("windows".to_owned(), json!([window]));
    Ok(merged)
}

/// The app's window, by the process that owns it, asked of the window
/// server through JavaScript for Automation; empty until the window is up.
/// The largest on the screen: the process also owns a menu bar's strips
/// and a hidden window.
fn window_of(run: &Run, pid: u32) -> Result<String, String> {
    let script = format!(
        "ObjC.import('CoreGraphics');
const area = (w) => w.kCGWindowBounds.Width * w.kCGWindowBounds.Height;
const w = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(0, 0)))
  .filter((w) => w.kCGWindowOwnerPID == {pid} && w.kCGWindowLayer == 0 && w.kCGWindowIsOnscreen)
  .sort((a, b) => area(b) - area(a))[0];
w ? String(w.kCGWindowNumber) : ''"
    );
    let said = run.run("osascript", &["-l", "JavaScript", "-e", &script])?;
    Ok(if said.ok {
        said.out.trim().to_owned()
    } else {
        String::new()
    })
}

/// The app opened, stopped with its group when dropped.
struct Opened(Child);

impl Drop for Opened {
    fn drop(&mut self) {
        let _ = steps::stop(&mut self.0);
    }
}

/// The Mac's app at its two sizes, its config app-for's for the run's site.
pub(super) fn on_mac(run: &Run, app: &MacApp) -> Result<(), String> {
    for (width, height) in app.sizes {
        let size = format!("{width}x{height}");
        println!("== the Mac's app, {size}");
        let size_config = run.here.join(format!("target/screens-config-{size}.json"));
        lanes::in_build_turn(&run.root, || {
            let config =
                app_for::made(&run.here, run.tauri, Made::Config(Config::Apple), &run.site)
                    .map_err(app_for::Failed::said)?;
            let merged = sized(app_for::parse(&config)?, &app.window, width, height)?;
            fs::write(&size_config, merged.to_string())
                .map_err(|error| format!("{}: {error}", size_config.display()))?;
            app_for::mac_bundle(&run.here, &size_config)
        })?;
        let bin = run.here.join(format!(
            "target/debug/bundle/macos/{}.app/Contents/MacOS/{}",
            run.name, app.binary
        ));
        let since = run.now()?;
        let opened = Opened(
            steps::command(&bin)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .process_group(0)
                .spawn()
                .map_err(|error| format!("{}: {error}", bin.display()))?,
        );
        let pid = opened.0.id();
        site_on_webkit(
            run,
            "the Mac's app",
            &since,
            &format!(" AND processID == {pid}"),
            &[],
        )?;
        let mut found = String::new();
        for _ in 0..20 {
            found = window_of(run, pid)?;
            if !found.is_empty() {
                break;
            }
            run.pause(1)?;
        }
        let at = run.out.join(format!("macos-{size}.png"));
        let at_text = at.display().to_string();
        if found.is_empty() {
            println!("   the Mac's app: no window to photograph, skipped");
        } else if !run
            .run("screencapture", &["-o", "-x", "-l", &found, &at_text])?
            .ok
            || fs::metadata(&at).map_or(true, |meta| meta.len() == 0)
        {
            println!(
                "   the Mac's app: no picture; allow Screen Recording for this terminal (System Settings, Privacy & Security)"
            );
        }
        drop(opened);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_config_gets_the_window_alone_at_its_size() {
        let window = json!({"title": "Shop", "width": 1280.0, "height": 800.0, "minWidth": 400});
        let given = json!({"build": {"devUrl": "x"}, "app": {"windows": [{"a": 1}, {"b": 2}]}});
        assert_eq!(
            sized(given, &window, 400, 600),
            Ok(json!({
                "build": {"devUrl": "x"},
                "app": {"windows": [{"title": "Shop", "width": 400, "height": 600, "minWidth": 400}]}
            }))
        );
        let bare = sized(json!({}), &window, 1, 2).expect("sized");
        assert_eq!(bare.pointer("/app/windows/0/width"), Some(&json!(1)));
        assert!(sized(json!([1]), &window, 1, 2).is_err());
        assert_eq!(points(&window, "width"), Ok(1280));
        assert_eq!(points(&window, "minWidth"), Ok(400));
        assert_eq!(points(&json!({"width": 1279.6}), "width"), Ok(1279));
        assert!(points(&window, "minHeight").is_err());
        assert!(points(&json!({"width": -3}), "width").is_err());
        let conf = json!({"mainBinaryName": "shop", "app": {"windows": [window]}});
        assert!(
            MacApp::of(&conf).is_err_and(|said| said == "tauri.conf.json: no window minHeight")
        );
    }
}
