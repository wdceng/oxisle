//! The emulators' pictures: booted if off as the app lanes boot theirs
//! (cold, no window, the software GPU), the app installed and opened on
//! the site, then upright, sideways and at the page's foot, each once the
//! screen has stopped changing (the webview draws a while after a turn or
//! a swipe, white meanwhile), stopped if this run booted it. adb turns and
//! swipes.

use std::{fs::File, path::Path, process::Stdio, time::Duration};

use crate::{
    lanes::{self, STOPPED, Taken, Use},
    steps,
};

use super::{Run, by_position, png_size, slug};

/// Whether the emulator's webview shows the site.
#[derive(Debug, PartialEq, Eq)]
enum Page {
    Site,
    /// Cloudflare's challenge ("Just a moment..."), which only a person
    /// passes.
    Challenge,
}

/// The emulators' serials `adb devices` lists, in any state (offline while
/// booting).
fn emulator_serials(devices: &str) -> Vec<String> {
    lanes::listed_devices(devices)
        .into_iter()
        .map(|(serial, _)| serial)
        .filter(|serial| serial.starts_with("emulator-"))
        .collect()
}

/// The webview's debugging socket in `/proc/net/unix`.
fn devtools_socket(unix: &str) -> Option<String> {
    const NAME: &str = "webview_devtools_remote_";
    unix.match_indices(NAME).find_map(|(at, _)| {
        let digits: String = unix[at + NAME.len()..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        (!digits.is_empty()).then(|| format!("{NAME}{digits}"))
    })
}

/// What the webview's first page on `host` shows, from its socket's /json.
fn page_state(json: &str, host: &str) -> Option<Page> {
    let pages: serde_json::Value = serde_json::from_str(json).ok()?;
    let page = pages.as_array()?.iter().find(|page| {
        page.get("type").and_then(serde_json::Value::as_str) == Some("page")
            && page
                .get("url")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|url| url.contains(host))
    })?;
    let title = page
        .get("title")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    Some(if title.starts_with("Just a moment") {
        Page::Challenge
    } else {
        Page::Site
    })
}

/// The screen's size, the last `<width>x<height>` `wm size` says (an
/// override after the physical one).
fn screen_size(said: &str) -> Option<(u64, u64)> {
    said.split_whitespace().rev().find_map(|word| {
        let (width, height) = word.split_once('x')?;
        Some((width.parse().ok()?, height.parse().ok()?))
    })
}

/// The adb commands that put back what a step changed on the emulator,
/// run when dropped, a stop or a failure included.
struct PutBack<'a> {
    serial: &'a str,
    commands: Vec<Vec<String>>,
}

impl Drop for PutBack<'_> {
    fn drop(&mut self) {
        for command in &self.commands {
            let words: Vec<&str> = command.iter().map(String::as_str).collect();
            lanes::adb_after(self.serial, &words);
        }
    }
}

/// The command that puts the `system` setting `key` back to `was`: deleted
/// where it had none.
fn setting_back(key: &str, was: &str) -> Vec<String> {
    let words: &[&str] = if was.is_empty() || was == "null" {
        &["shell", "settings", "delete", "system", key]
    } else {
        &["shell", "settings", "put", "system", key, was]
    };
    words.iter().map(|word| (*word).to_owned()).collect()
}

impl Run<'_> {
    /// `adb` on the device `serial`.
    fn adb(&self, serial: &str, args: &[&str]) -> Result<lanes::Ran, String> {
        lanes::adb_on(&self.work, serial, args)
    }

    /// `adb` on `serial` whose failure stops the pictures with adb's words.
    fn adb_must(&self, serial: &str, args: &[&str]) -> Result<lanes::Ran, String> {
        lanes::adb_must(&self.work, serial, args)
    }

    /// A setting of the emulator's `system` table, as it answers.
    fn setting(&self, serial: &str, key: &str) -> Result<String, String> {
        Ok(self
            .adb_must(serial, &["shell", "settings", "get", "system", key])?
            .out
            .replace('\r', "")
            .trim()
            .to_owned())
    }
}

/// The serial of the emulator of `avd` among the emulators listed.
fn serial_of(run: &Run, avd: &str, listed: &[String]) -> Result<Option<String>, String> {
    for serial in listed {
        let name = run.adb(serial, &["emu", "avd", "name"])?.out;
        if name.lines().next().map(str::trim) == Some(avd) {
            return Ok(Some(serial.clone()));
        }
    }
    Ok(None)
}

/// Waits until the emulator's webview shows the site, asked over its
/// debugging socket. Cloudflare's challenge is not the site: a device
/// still on it at the end of the wait is skipped, with how to pass it once.
fn site_on_emulator(run: &Run, avd: &str, serial: &str) -> Result<Option<Page>, String> {
    let mut socket = None;
    for _ in 0..run.wait {
        socket = devtools_socket(&run.adb(serial, &["shell", "cat", "/proc/net/unix"])?.out);
        if socket.is_some() {
            break;
        }
        run.pause(1)?;
    }
    let Some(socket) = socket else {
        println!("   {avd}: no webview to ask, photographed as it is");
        return Ok(None);
    };
    let forward = format!("localabstract:{socket}");
    let port = run
        .adb_must(serial, &["forward", "tcp:0", &forward])?
        .out
        .trim()
        .to_owned();
    let _removed = PutBack {
        serial,
        commands: vec![vec![
            "forward".to_owned(),
            "--remove".to_owned(),
            format!("tcp:{port}"),
        ]],
    };
    let url = format!("http://localhost:{port}/json");
    let mut page = None;
    for _ in 0..run.wait {
        let said = run.run("curl", &["-s", "--max-time", "5", &url])?;
        page = page_state(&said.out, &run.android_host);
        if page == Some(Page::Site) {
            break;
        }
        run.pause(1)?;
    }
    match page {
        Some(Page::Challenge) => {
            println!("   {avd}: still on Cloudflare's challenge, skipped. Pass it once by hand:");
            println!(
                "   {}/emulator/emulator -avd {avd} -gpu swiftshader_indirect   # open the app, tick the box, close the emulator",
                lanes::android_sdk()
            );
        }
        None => println!(
            "   {avd}: the site not seen within {}s, photographed as it is",
            run.wait
        ),
        Some(Page::Site) => {}
    }
    Ok(page)
}

/// An emulator up with the app open on the site: booted if off (awake
/// for the run), one found running waited for; the app installed and
/// opened, the site waited for. The emulator, or none where it is skipped
/// (not on this Mac, its port another emulator's, would not boot or
/// install, still on Cloudflare's challenge), having said why.
fn emulator_up(run: &Run, avd: &str, port: u16, apk: &Path) -> Result<Option<Taken>, String> {
    if !lanes::avd_exists(avd)? {
        println!("== {avd}: not on this Mac, skipped");
        return Ok(None);
    }
    println!("== {avd}");
    let devices = run.run(&lanes::adb(), &["devices"])?.out;
    let listed = emulator_serials(&devices);
    // Its own emulator, booting or up, is borrowed and waited for.
    let taken = match serial_of(run, avd, &listed)? {
        Some(serial) => {
            if !lanes::emulator_booted(&run.work, &serial, || true)? {
                println!("   {avd}: did not finish booting in three minutes, skipped");
                return Ok(None);
            }
            Taken::Borrowed(serial)
        }
        None => {
            // Another emulator on the port would answer for this one.
            let device = format!("emulator-{port}");
            if listed.contains(&device) {
                println!("   {avd}: {device} is another emulator's, skipped (tauri.screens)");
                return Ok(None);
            }
            match lanes::boot_emulator(&run.work, avd, port, None, Use::Pictures, None) {
                Ok(booted) => {
                    let taken = Taken::Booted(booted);
                    // A long wait let the screen sleep, its last picture black.
                    run.adb_must(taken.id(), &["shell", "svc", "power", "stayon", "true"])?;
                    run.adb_must(
                        taken.id(),
                        &["shell", "input", "keyevent", "KEYCODE_WAKEUP"],
                    )?;
                    taken
                }
                Err(said) if said == STOPPED => return Err(said),
                Err(said) => {
                    println!("   {avd}: did not boot, skipped: {said}");
                    return Ok(None);
                }
            }
        }
    };
    let serial = taken.id().to_owned();
    lanes::package_manager_up(&run.work, &serial)?;
    let apk = apk.display().to_string();
    match lanes::installed(
        || run.adb(&serial, &["install", "-r", &apk]),
        |last| format!("the app would not install: {last}"),
    ) {
        Ok(()) => {}
        Err(said) if said == STOPPED => return Err(said),
        Err(said) => {
            println!("   {avd}: {said}, skipped");
            return Ok(None);
        }
    }
    // The Mac's own site: `localhost` on an emulator is the emulator, so
    // the site's port is carried over to the Mac's.
    if run.android_host.starts_with("localhost") || run.android_host.starts_with("127.0.0.1") {
        let tcp = format!("tcp:{}", run.site_port);
        run.adb_must(&serial, &["reverse", &tcp, &tcp])?;
    }
    run.adb_must(&serial, &["shell", "am", "force-stop", &run.app_id])?;
    let activity = format!("{}/{}", run.app_id, run.tauri.activity);
    run.adb_must(&serial, &["shell", "am", "start", "-n", &activity])?;
    if site_on_emulator(run, avd, &serial)? == Some(Page::Challenge) {
        return Ok(None);
    }
    Ok(Some(taken))
}

/// The emulator's screen into `picture`; adb's failure or its 30 s out a
/// failure too.
fn screencap(serial: &str, picture: &str) -> Result<(), String> {
    let file = File::create(picture).map_err(|error| format!("{picture}: {error}"))?;
    let mut command = steps::command(lanes::adb());
    command
        .args(["-s", serial, "exec-out", "screencap", "-p"])
        .stdout(file)
        .stderr(Stdio::null());
    match steps::run(&mut command, Some(Duration::from_secs(30))) {
        Ok(steps::Outcome::Stopped) => Err(STOPPED.to_owned()),
        Ok(steps::Outcome::Exited(status)) if status.success() => Ok(()),
        Ok(steps::Outcome::Exited(status)) => Err(format!("adb screencap failed: {status}")),
        Ok(steps::Outcome::OutOfTime) => Err("adb screencap: no picture within 30 s".to_owned()),
        Err(error) => Err(format!("adb screencap: {error:#}")),
    }
}

/// The emulator's picture once its screen has stopped changing: two
/// seconds apart until two in a row are the same, up to 20 s.
fn settled(run: &Run, serial: &str, picture: &str) -> Result<(), String> {
    let last = format!("{picture}.last");
    screencap(serial, picture)?;
    for _ in 0..10 {
        run.pause(2)?;
        std::fs::rename(picture, &last).map_err(|error| format!("{picture}: {error}"))?;
        screencap(serial, picture)?;
        if std::fs::read(picture).ok() == std::fs::read(&last).ok() {
            break;
        }
    }
    let _ = std::fs::remove_file(last);
    Ok(())
}

/// The emulator on its side and back, a picture each way, its own
/// rotation settings put back as they were however this ends.
fn turned(run: &Run, serial: &str, at: &str) -> Result<(), String> {
    let shot = format!("{at}-shot.png");
    settled(run, serial, &shot)?;
    by_position(&shot, at)?;
    let mut put_back = PutBack {
        serial,
        commands: Vec::new(),
    };
    for key in ["accelerometer_rotation", "user_rotation"] {
        let was = run.setting(serial, key)?;
        put_back.commands.push(setting_back(key, &was));
    }
    let put = |key: &str, value: &str| {
        run.adb_must(serial, &["shell", "settings", "put", "system", key, value])
    };
    put("accelerometer_rotation", "0")?;
    put("user_rotation", "1")?;
    run.pause(3)?;
    settled(run, serial, &shot)?;
    by_position(&shot, at)?;
    put("user_rotation", "0")?;
    run.pause(3)?;
    settled(run, serial, &shot)?;
    let _ = std::fs::remove_file(&shot);
    drop(put_back);
    Ok(())
}

/// One emulator, up with the app on the site, then its three pictures,
/// and stopped if this run booted it.
pub(super) fn on_emulator(run: &Run, avd: &str, port: u16, apk: &Path) -> Result<(), String> {
    let Some(taken) = emulator_up(run, avd, port, apk)? else {
        return Ok(());
    };
    let serial = taken.id();
    let at = run.out.join(slug(avd)).display().to_string();
    turned(run, serial, &at)?;
    // Flings up to the page's foot, then a short swipe back down: with a
    // finger the "↑" shows only while the page scrolls back up. At the
    // screen's right edge, where no link stands: one landed as a tap.
    let said = run.adb_must(serial, &["shell", "wm", "size"])?.out;
    let (width, height) =
        screen_size(&said).ok_or_else(|| format!("{avd}: no screen size in {said:?}"))?;
    let x = (width * 19 / 20).to_string();
    let swipe = |from: u64, to: u64, length: &str| {
        run.adb_must(
            serial,
            &[
                "shell",
                "input",
                "swipe",
                &x,
                &from.to_string(),
                &x,
                &to.to_string(),
                length,
            ],
        )
    };
    for _ in 0..12 {
        swipe(height * 3 / 4, height / 4, "100")?;
    }
    run.pause(2)?;
    swipe(height / 2, height * 3 / 5, "300")?;
    let bottom = format!("{at}-bottom.png");
    settled(run, serial, &bottom)?;
    png_size(&bottom).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_emulators_listed_are_those_in_any_state() {
        let devices = "List of devices attached\nemulator-5554\tdevice\nemulator-5556\toffline\nR58M\tdevice\n\n";
        assert_eq!(
            emulator_serials(devices),
            ["emulator-5554", "emulator-5556"]
        );
        assert!(emulator_serials("List of devices attached\n").is_empty());
    }

    #[test]
    fn a_setting_without_a_value_is_put_back_deleted() {
        assert_eq!(
            setting_back("user_rotation", "1"),
            ["shell", "settings", "put", "system", "user_rotation", "1"]
        );
        for none in ["", "null"] {
            assert_eq!(
                setting_back("accelerometer_rotation", none),
                [
                    "shell",
                    "settings",
                    "delete",
                    "system",
                    "accelerometer_rotation"
                ]
            );
        }
    }

    #[test]
    fn the_webviews_socket_is_its_name_and_number() {
        let unix = "0000: 00000002 00010000 @chrome_devtools_remote\n\
                    0000: 00000002 00010000 @webview_devtools_remote_4321\n";
        assert_eq!(
            devtools_socket(unix).as_deref(),
            Some("webview_devtools_remote_4321")
        );
        assert_eq!(devtools_socket("@webview_devtools_remote_\n"), None);
    }

    #[test]
    fn the_webview_shows_the_site_or_cloudflares_challenge() {
        let json = |title: &str| {
            format!(
                r#"[{{"type": "service_worker", "url": "http://10.0.2.2:3100/sw.js", "title": ""}},
                    {{"type": "page", "url": "http://10.0.2.2:3100/", "title": "{title}"}}]"#
            )
        };
        assert_eq!(page_state(&json("Shop"), "10.0.2.2:3100"), Some(Page::Site));
        assert_eq!(
            page_state(&json("Just a moment..."), "10.0.2.2:3100"),
            Some(Page::Challenge)
        );
        assert_eq!(page_state(&json("Shop"), "elsewhere"), None);
        assert_eq!(page_state("not json", "x"), None);
    }

    #[test]
    fn the_screens_size_is_the_last_wm_says() {
        assert_eq!(
            screen_size("Physical size: 1080x2400\r\n"),
            Some((1080, 2400))
        );
        assert_eq!(
            screen_size("Physical size: 1440x3120\nOverride size: 1080x2340\n"),
            Some((1080, 2340))
        );
        assert_eq!(screen_size("error: no devices"), None);
    }
}
