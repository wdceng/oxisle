//! An app lane's start over: once its device is up and the app built, the
//! app installed over the last green build the lane kept, then fresh, each
//! start launched and watched for 10 s, a line each in the lane's
//! started.txt, which the lane's own test reads. An app that aborted on its
//! first launch after an install passed every lane that only installed
//! over its last build.

use std::{
    collections::BTreeSet,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use crate::{Lanes, Native, Settings, app_for, nextest, running, site, steps};

use super::{
    devices::{self, Booted, Ran, last_lines, pause, reports_since, run},
    table::{self, Given},
};

/// How many times an install is tried, and the pause between.
const INSTALL_TRIES: u32 = 5;
const INSTALL_PAUSE: Duration = Duration::from_secs(5);
/// How long a start is watched.
const WATCHED: Duration = Duration::from_secs(10);
/// Android's own start after an install: looked for up to 5 s, 250 ms
/// apart, 20 looks at most (the tests' pauses are none).
const OWN_START_WITHIN: Duration = Duration::from_secs(5);
const OWN_START_LOOKS: u32 = 20;
const OWN_START_PAUSE: Duration = Duration::from_millis(250);
/// The start whose folder is kept whatever came of it.
const OVER: &str = "over the last green build";
/// The kept build's own start, and the new build's fresh one.
const KEPT: &str = "the last green build";
const FRESH: &str = "fresh install";

/// What an app lane's start over needs.
pub struct Start<'a> {
    /// The lane's folder: started.txt, started.mark, the why-*/ folders.
    dir: &'a Path,
    /// The folder of the build the lane kept at its last green run.
    kept: PathBuf,
    /// The app's id (`tauri.conf.json`'s identifier).
    app_id: String,
    /// The Android activity started (`.MainActivity`).
    activity: &'static str,
    /// The Android permissions granted after the fresh install.
    grants: &'static [&'static str],
}

/// The native apps' settings where `lane` is one of their lanes.
pub fn native_of(settings: &Settings, lane: &str) -> Option<Native> {
    settings
        .native
        .filter(|native| native.lanes.contains(&lane))
}

/// The lane `lane`'s start, its files in `dir`: the native apps' where it
/// is one of their lanes, else the Tauri app's; refused where the project
/// has no Tauri app or its config names no id.
pub fn start<'a>(
    root: &Path,
    settings: &Settings,
    lanes: &Lanes,
    lane: &str,
    dir: &'a Path,
) -> Result<Start<'a>, String> {
    let (app_id, activity, grants) = if let Some(native) = native_of(settings, lane) {
        (native.app_id.to_owned(), native.activity, &[][..])
    } else {
        let (Some(folder), Some(tauri)) = (settings.app, settings.tauri) else {
            return Err("no Tauri app in the settings (app, tauri)".to_owned());
        };
        (
            app_for::identifier(&root.join(folder))?,
            tauri.activity,
            tauri.grants,
        )
    };
    Ok(Start {
        dir,
        kept: root
            .join(site::TARGET)
            .join("kept")
            .join(kept_kind(lanes, lane)),
        app_id,
        activity,
        grants,
    })
}

/// A native app's debug build for the lane's device, its output in the
/// lane's folder `dir`: the `.app` for the Simulator, or the `.apk`.
pub fn native_built(
    root: &Path,
    native: &Native,
    device: &Given,
    dir: &Path,
) -> Result<PathBuf, String> {
    match device {
        Given::Simulator(_) => {
            let (project, scheme, _) = native
                .ios
                .ok_or("a native iOS lane with no Xcode project (native.ios)")?;
            let derived = dir.join("derived");
            let project = root.join(project).display().to_string();
            let derived_path = derived.display().to_string();
            let built = run(
                dir,
                "xcodebuild",
                &[
                    "build",
                    "-project",
                    &project,
                    "-scheme",
                    scheme,
                    "-configuration",
                    "Debug",
                    "-sdk",
                    "iphonesimulator",
                    "-derivedDataPath",
                    &derived_path,
                ],
                None,
            )?;
            let _ = fs::write(dir.join("build.txt"), built.said());
            if !built.ok {
                return Err(format!(
                    "the native iPhone app's build failed: {} ({}/build.txt)",
                    last_lines(&built.said(), 1),
                    dir.display()
                ));
            }
            kept(&derived.join("Build/Products/Debug-iphonesimulator"), "app").ok_or_else(|| {
                format!("the native iPhone app's build left no .app in {derived_path}")
            })
        }
        Given::Emulator { .. } => {
            let (gradle, _, java) = native
                .android
                .ok_or("a native Android lane with no Gradle project (native.android)")?;
            let gradle = root.join(gradle);
            let java = app_for::java_home(java);
            let mut build = steps::command(gradle.join("gradlew"));
            build
                .arg("-p")
                .arg(&gradle)
                .arg("assembleDebug")
                .env("ANDROID_HOME", devices::android_sdk())
                .env("JAVA_HOME", java);
            let out = dir.join("build.txt");
            let file =
                fs::File::create(&out).map_err(|error| format!("{}: {error}", out.display()))?;
            let err = file.try_clone().map_err(|error| error.to_string())?;
            build
                .stdout(file)
                .stderr(err)
                .stdin(std::process::Stdio::null());
            match steps::run(&mut build, None).map_err(|error| format!("{error:#}"))? {
                steps::Outcome::Exited(status) if status.success() => {}
                steps::Outcome::Stopped => return Err(devices::STOPPED.to_owned()),
                _ => {
                    return Err(format!(
                        "the native Android app's build failed: {} ({})",
                        last_lines(&nextest::read(&out), 1),
                        out.display()
                    ));
                }
            }
            let apk = gradle.join("app/build/outputs/apk/debug/app-debug.apk");
            if apk.is_file() {
                Ok(apk)
            } else {
                Err(format!(
                    "the native Android app's build left no {}",
                    apk.display()
                ))
            }
        }
    }
}

impl Start<'_> {
    /// The app's id, which the tests start or attach to (E2E_APP).
    pub fn app_id(&self) -> &str {
        &self.app_id
    }
}

/// What started.txt says of the starts.
#[derive(Debug, PartialEq, Eq)]
struct Judged {
    /// The new build's own starts, over the kept one and fresh, failed.
    failed: bool,
    /// The kept build no longer starts itself.
    kept_fell: bool,
}

/// The starts in started.txt's `text` judged.
fn judged(text: &str) -> Judged {
    let lines: Vec<&str> = text.lines().collect();
    let fell = |prefixes: &[&str]| {
        lines.iter().any(|line| {
            prefixes.iter().any(|prefix| {
                line.strip_prefix(prefix).is_some_and(|rest| {
                    rest.starts_with(": crashed") || rest.starts_with(": did not stay up")
                })
            })
        })
    };
    let fresh = format!("{FRESH}: started");
    Judged {
        failed: fell(&[OVER, FRESH]) || !lines.iter().any(|line| *line == fresh),
        kept_fell: fell(&[KEPT]),
    }
}

/// The STARTS line and every start's, where the lane's folder `dir` has a
/// started.txt whose new build's starts failed; none on any other lane.
pub fn starts_said(dir: &Path) -> Option<String> {
    let path = dir.join("started.txt");
    let text = nextest::text_of(&path)?;
    if !judged(&text).failed {
        return None;
    }
    let mut said = format!(
        "{}the app crashed or went away ({}):\n",
        nextest::STARTS,
        path.display()
    );
    for line in text.lines() {
        said.push_str(&format!("     {line}\n"));
    }
    Some(said)
}

/// The app's starts judged by the lane as well as by its test, which a
/// filtered run leaves out: whether the new build's failed (its summary's
/// STARTS line); a kept build that no longer starts said and dropped,
/// never held against the new one.
pub fn judge_starts(start: &Start) -> bool {
    let judged = judged(&nextest::read(&start.dir.join("started.txt")));
    if judged.kept_fell {
        println!(
            "   the kept build no longer starts; dropped: {}",
            start.kept.display()
        );
        let _ = fs::remove_dir_all(&start.kept);
    }
    judged.failed
}

/// `work` done in the `app-build` turn, one app build at a time in the
/// checkout `root`, the turn let go once it is done.
pub(crate) fn in_build_turn<T>(
    root: &Path,
    work: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let turn = running::turn(root, "app-build", std::process::id()).map_err(|said| {
        if said == devices::STOPPED {
            said
        } else {
            format!("the app's build got no turn (app-build): {said}")
        }
    })?;
    let done = work();
    drop(turn);
    done
}

/// The app `build` gives, built in its turn and copied into `folder`
/// before the turn is let go, so no other build changes it: the copy.
pub(crate) fn built_in_turn(
    root: &Path,
    folder: &Path,
    build: impl FnOnce() -> Result<PathBuf, String>,
) -> Result<PathBuf, String> {
    in_build_turn(root, || copied(&build()?, folder))
}

/// The app `built` copied into `folder` in place of what it held: the
/// copy's path. Copied beside it first, so a copy cut short leaves the
/// folder as it was, never half an app.
pub fn copied(built: &Path, folder: &Path) -> Result<PathBuf, String> {
    let (Some(name), Some(own)) = (built.file_name(), folder.file_name()) else {
        return Err(format!(
            "{} or {} names no file",
            built.display(),
            folder.display()
        ));
    };
    let beside = folder.with_file_name(format!("{}.new", own.to_string_lossy()));
    let _ = fs::remove_dir_all(&beside);
    fs::create_dir_all(&beside).map_err(|error| format!("{}: {error}", beside.display()))?;
    let into = beside.display().to_string();
    if !steps::quiet("cp", &["-R", &built.display().to_string(), &into]) {
        let _ = fs::remove_dir_all(&beside);
        return Err(format!("{} not copied into {into}", built.display()));
    }
    let _ = fs::remove_dir_all(folder);
    fs::rename(&beside, folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    Ok(folder.join(name))
}

/// The app `built` kept in place of the last, the next run's start over it.
pub fn keep(start: &Start, built: &Path) {
    if let Err(said) = copied(built, &start.kept) {
        eprintln!("the build not kept: {said}");
    }
}

/// The last run's why-*/ folders gone from the lane's folder `dir`.
pub fn clear_why(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with("why-") {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// The first build in `folder` by name with `extension` (`app`, `apk`).
fn kept(folder: &Path, extension: &str) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ending| ending == extension))
        .collect();
    found.sort();
    found.into_iter().next()
}

/// The kept build's kind, the lane without its system (`app-ios-27`:
/// `app-ios`), so a kept build outlives a system's bump.
fn kept_kind<'a>(lanes: &Lanes, lane: &'a str) -> &'a str {
    table::app_lane(lanes, lane).map_or(lane, |(kind, _)| kind)
}

/// The app `built` started over on the booted `device`, its started.txt
/// begun afresh.
pub fn start_over(
    start: &Start,
    device: &Given,
    booted: &Booted,
    built: &Path,
) -> Result<(), String> {
    let lines = start.dir.join("started.txt");
    fs::write(&lines, "").map_err(|error| format!("{}: {error}", lines.display()))?;
    match device {
        Given::Simulator(name) => ios(start, &booted.id, name, built),
        Given::Emulator { avd, .. } => android(start, &booted.id, avd, built),
    }
}

/// The start's line added to the lane's started.txt.
fn started(dir: &Path, line: &str) {
    let path = dir.join("started.txt");
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

/// An install tried five times, 5 s apart (a fresh boot says it is done a
/// moment before it takes one); `refused` says the last try's words.
pub(crate) fn installed(
    mut install: impl FnMut() -> Result<Ran, String>,
    refused: impl Fn(String) -> String,
) -> Result<(), String> {
    let mut said = install()?;
    for _ in 1..INSTALL_TRIES {
        if said.ok {
            return Ok(());
        }
        pause(INSTALL_PAUSE)?;
        said = install()?;
    }
    if said.ok {
        Ok(())
    } else {
        Err(refused(last_lines(&said.said(), 1)))
    }
}

// ------------------------------------------------------------------ iOS

/// `simctl <args>` in the lane's folder.
fn simctl(start: &Start, args: &[&str]) -> Result<Ran, String> {
    let mut all = vec!["simctl"];
    all.extend_from_slice(args);
    run(start.dir, "xcrun", &all, None)
}

/// The iPhone app started over on the Simulator `id` (`name`).
fn ios(start: &Start, id: &str, name: &str, built: &Path) -> Result<(), String> {
    let app_id = start.app_id.as_str();
    let install = |bundle: &Path| {
        let bundle = bundle.display().to_string();
        installed(
            || simctl(start, &["install", id, &bundle]),
            |last| format!("the iPhone app would not install on {name}: {last}"),
        )
    };
    simctl(start, &["uninstall", id, app_id])?;
    let mut usable = true;
    if let Some(earlier) = kept(&start.kept, "app") {
        let own = install(&earlier).and_then(|()| ios_watch(start, id, &earlier, KEPT));
        usable = kept_usable(start, own)?;
        if usable {
            install(built)?;
            ios_watch(start, id, built, OVER)?;
        }
        simctl(start, &["uninstall", id, app_id])?;
    } else {
        started(start.dir, &format!("{KEPT}: none kept yet"));
    }
    // A first launch as on a new phone: the keychain, which an uninstall
    // leaves, emptied too.
    simctl(start, &["keychain", id, "reset"])?;
    install(built)?;
    drop_unusable(start, usable);
    ios_watch(start, id, built, FRESH)
}

/// Whether the kept build's `own` install and start went through, whatever
/// the start was judged; an error of it is said, never the lane's: it would
/// stop every run after it too. A stop goes on.
fn kept_usable(start: &Start, own: Result<(), String>) -> Result<bool, String> {
    match own {
        Err(said) if said == devices::STOPPED => Err(said),
        Err(said) => {
            started(start.dir, &format!("{KEPT}: not usable, dropped ({said})"));
            Ok(false)
        }
        Ok(()) => Ok(true),
    }
}

/// The kept build dropped where it was not `usable`, once the new one
/// installed: a device that takes no app at all drops none.
fn drop_unusable(start: &Start, usable: bool) {
    if !usable {
        let _ = fs::remove_dir_all(&start.kept);
    }
}

/// The app in `bundle` launched and watched for 10 s: a crash report since
/// the launch, or no process of the app's left, is said; `what` says which
/// start.
fn ios_watch(start: &Start, id: &str, bundle: &Path, what: &str) -> Result<(), String> {
    // The watched bundle's own executable: the kept one's may differ.
    let plist = bundle.join("Info.plist").display().to_string();
    let read = run(
        start.dir,
        "plutil",
        &["-extract", "CFBundleExecutable", "raw", "-o", "-", &plist],
        None,
    )?;
    let exe = read.out.trim().to_owned();
    if !read.ok || exe.is_empty() {
        return Err(format!(
            "the iPhone app's {plist} names no executable: {}",
            last_lines(&read.said(), 1)
        ));
    }
    let mark = start.dir.join("started.mark");
    fs::write(&mark, "").map_err(|error| format!("{}: {error}", mark.display()))?;
    let since = fs::metadata(&mark).and_then(|meta| meta.modified()).ok();
    simctl(start, &["launch", id, &start.app_id])?;
    pause(WATCHED)?;
    let crash = reports_since(&devices::reports(), since, |file| {
        file.starts_with(exe.as_str())
    })
    .into_iter()
    .next();
    let listed = simctl(start, &["spawn", id, "launchctl", "list"])?;
    match crash {
        Some(report) => started(
            start.dir,
            &format!("{what}: crashed ({})", report.display()),
        ),
        None if !ios_running(&listed.out, &start.app_id) => {
            started(start.dir, &format!("{what}: did not stay up"));
        }
        None => started(start.dir, &format!("{what}: started")),
    }
    simctl(start, &["terminate", id, &start.app_id])?;
    Ok(())
}

/// Whether `launchctl list` lists the app `app_id` running, by its pid.
pub(crate) fn ios_running(listed: &str, app_id: &str) -> bool {
    let wanted = format!("UIKitApplication:{app_id}");
    listed.lines().any(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        fields.len() >= 3
            && fields[2].starts_with(&wanted)
            && !fields[0].is_empty()
            && fields[0].bytes().all(|byte| byte.is_ascii_digit())
    })
}

// -------------------------------------------------------------- Android

/// The process a crash buffer's `line` names ("pid 1234 (…)", "pid: 1234,",
/// "PID: 1234"), the word not inside another; none where it names none.
fn crash_pid(line: &str) -> Option<&str> {
    let bytes = line.as_bytes();
    (0..bytes.len()).find_map(|at| {
        let word = line.get(at..)?;
        if !(word.starts_with("pid") || word.starts_with("PID")) {
            return None;
        }
        if at > 0 && bytes[at - 1].is_ascii_alphabetic() {
            return None;
        }
        let rest = word.get(3..)?;
        let rest = rest.strip_prefix(':').unwrap_or(rest);
        let rest = rest.strip_prefix(' ')?;
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        (digits > 0).then(|| &rest[..digits])
    })
}

/// Whether `dumpsys activity activities` shows the app `app_id` resumed.
fn resumed(activities: &str, app_id: &str) -> bool {
    let wanted = format!("{app_id}/");
    activities.lines().any(|line| {
        line.find("ResumedActivity")
            .is_some_and(|at| line[at..].contains(&wanted))
    })
}

/// `ids`, or `none` where it is empty.
fn or_none(ids: &str) -> &str {
    if ids.is_empty() { "none" } else { ids }
}

/// The Android app's start over on the emulator `serial` (`avd`).
struct Android<'a> {
    start: &'a Start<'a>,
    serial: &'a str,
    avd: &'a str,
    /// The APKs last and next to last installed, and the app's processes
    /// just before and after that install.
    installed: String,
    installed_before: String,
    pids_before_install: String,
    pids_after_install: String,
}

impl Android<'_> {
    fn adb(&self, args: &[&str]) -> Result<Ran, String> {
        devices::adb_on(self.start.dir, self.serial, args)
    }

    /// `adb` whose failure stops the start over, its output.
    fn must(&self, args: &[&str]) -> Result<String, String> {
        Ok(devices::adb_must(self.start.dir, self.serial, args)?.out)
    }

    /// The crash buffer, read through `run` so a stop ends the read.
    fn crashes(&self) -> Result<String, String> {
        self.must(&["logcat", "-b", "crash", "-d"])
    }

    /// The app's processes' ids, as `pidof` says them.
    fn pids(&self) -> Result<String, String> {
        let said = self.adb(&["shell", "pidof", &self.start.app_id])?;
        Ok(said.out.replace('\r', "").trim().to_owned())
    }

    /// The APK `apk` installed over what is there.
    fn install(&mut self, apk: &Path) -> Result<(), String> {
        let apk = apk.display().to_string();
        self.pids_before_install = self.pids()?;
        installed(
            || self.adb(&["install", "-r", &apk]),
            |last| format!("the app would not install on {}: {last}", self.avd),
        )?;
        self.installed_before = std::mem::replace(&mut self.installed, apk);
        self.pids_after_install = self.pids()?;
        Ok(())
    }

    /// Android's own start after an install that ended the app running,
    /// waited for before the lane's: an update ends the app in front and
    /// starts its activity again itself, and a start beside it made a
    /// second activity. Up to 5 s; where none comes, Android starts none.
    fn own_start(&self, what: &str) -> Result<(), String> {
        if self.pids_before_install.is_empty() {
            return Ok(());
        }
        let until = Instant::now() + OWN_START_WITHIN;
        for _ in 0..OWN_START_LOOKS {
            if Instant::now() >= until {
                break;
            }
            let said = self.adb(&["shell", "dumpsys", "activity", "activities"])?;
            if resumed(&said.out, &self.start.app_id) {
                started(
                    self.start.dir,
                    &format!(
                        "Android started the app again itself after the install ({what}), the lane's start waited for it"
                    ),
                );
                return Ok(());
            }
            pause(OWN_START_PAUSE)?;
        }
        Ok(())
    }

    /// The app launched and watched for 10 s, its crashes read from the
    /// crash buffer (a native one too). A crash is the start's unless its
    /// line names a process that ran before the install, which the install
    /// ended: that one is said on a line of its own. The start stays up
    /// while a process it found or made runs 10 s on. Whatever went wrong
    /// keeps what Android said in why-<start>/.
    fn watch(&self, what: &str) -> Result<(), String> {
        let slug = what.replace(' ', "-");
        let earlier: BTreeSet<&str> = self.pids_before_install.split_whitespace().collect();
        // Emptied before Android's own start, so a crash of it is read too.
        self.adb(&["logcat", "-b", "crash", "-c"])?;
        self.own_start(what)?;
        let before = self.pids()?;
        let component = format!("{}/{}", self.start.app_id, self.start.activity);
        self.must(&["shell", "am", "start", "-W", "-n", &component])?;
        let after = self.pids()?;
        let made: Vec<&str> = after
            .split_whitespace()
            .filter(|pid| !earlier.contains(pid))
            .collect();
        pause(WATCHED)?;
        let now = self.pids()?;
        let running: BTreeSet<&str> = now.split_whitespace().collect();
        // No process to follow (it ended before `pidof`): any of the app's.
        let stayed = if made.is_empty() {
            !running.is_empty()
        } else {
            made.iter().any(|pid| running.contains(pid))
        };
        let crashes = self.crashes()?;
        let (mut theirs, mut charged) = (None, None);
        for line in crashes
            .lines()
            .filter(|line| line.contains(self.start.app_id.as_str()))
        {
            let pid = crash_pid(line);
            if pid.is_some_and(|pid| earlier.contains(pid)) {
                theirs.get_or_insert(line);
            } else if charged.is_none() {
                // The process's first line, the abort's own words, where
                // logcat's third column, the writer's id, is the process.
                let first = pid.and_then(|pid| {
                    crashes
                        .lines()
                        .find(|each| each.split_whitespace().nth(2) == Some(pid))
                });
                charged = Some(first.unwrap_or(line));
            }
        }
        let ids = format!(
            "before the install: {}; after it: {}; before the start: {}; after it: {}; 10 s on: {}",
            or_none(&self.pids_before_install),
            or_none(&self.pids_after_install),
            or_none(&before),
            or_none(&after),
            or_none(&now)
        );
        if let Some(theirs) = theirs {
            started(
                self.start.dir,
                &format!(
                    "an earlier process's crash, not the start's ({what}, why-{slug}/): {theirs}"
                ),
            );
        }
        if let Some(charged) = charged {
            started(
                self.start.dir,
                &format!("{what}: crashed ({charged}; why-{slug}/)"),
            );
        } else if !stayed {
            started(
                self.start.dir,
                &format!("{what}: did not stay up ({ids}; why-{slug}/)"),
            );
        } else {
            started(self.start.dir, &format!("{what}: started"));
        }
        // The update's start keeps what it did whatever came of it.
        if theirs.is_some() || charged.is_some() || !stayed || what == OVER {
            self.why(&slug, &ids)?;
        }
        Ok(())
    }

    /// What Android said around a start, kept in the lane's why-<slug>/:
    /// the processes' ids, the log's last 400 lines, the crash and events
    /// buffers, the activities, the native crashes' tombstones, symbolised
    /// against each installed APK's own libraries.
    fn why(&self, slug: &str, ids: &str) -> Result<(), String> {
        let dir = self.start.dir.join(format!("why-{slug}"));
        fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        let _ = fs::write(dir.join("pids.txt"), format!("{ids}\n"));
        let keep = |name: &str, args: &[&str]| -> Result<(), String> {
            let said = self.adb(args)?;
            let _ = fs::write(dir.join(name), said.out);
            Ok(())
        };
        keep("log.txt", &["logcat", "-d", "-t", "400"])?;
        let _ = fs::write(dir.join("crash.txt"), self.crashes()?);
        keep("events.txt", &["logcat", "-b", "events", "-d"])?;
        keep(
            "activities.txt",
            &["shell", "dumpsys", "activity", "activities"],
        )?;
        // A tag a call: dropbox keeps an entry only where every word given
        // matches it.
        let mut tombstones = String::new();
        for tag in ["SYSTEM_TOMBSTONE", "data_app_native_crash"] {
            tombstones.push_str(
                &self
                    .adb(&["shell", "dumpsys", "dropbox", "--print", tag])?
                    .out,
            );
        }
        let _ = fs::write(dir.join("tombstones.txt"), tombstones);
        self.symbolise(&self.installed, &dir, "new")?;
        if !self.installed_before.is_empty() && self.installed_before != self.installed {
            self.symbolise(&self.installed_before, &dir, "earlier")?;
        }
        Ok(())
    }

    /// The crash buffer and the tombstones in `dir` symbolised by ndk-stack
    /// against the APK `apk`'s libraries, into files named by `name`.
    fn symbolise(&self, apk: &str, dir: &Path, name: &str) -> Result<(), String> {
        let Ok(ndk) = devices::android_ndk() else {
            return Ok(());
        };
        let ndk_stack = Path::new(&ndk).join("ndk-stack");
        if !ndk_stack.is_file() || !Path::new(apk).is_file() {
            return Ok(());
        }
        let libs =
            Removed(std::env::temp_dir().join(format!("lane-libs-{}-{name}", std::process::id())));
        fs::create_dir_all(&libs.0).map_err(|error| format!("{}: {error}", libs.0.display()))?;
        let libs_text = libs.0.display().to_string();
        run(
            self.start.dir,
            "unzip",
            &["-qjo", apk, "lib/arm64-v8a/*", "-d", &libs_text],
            None,
        )?;
        let ndk_stack = ndk_stack.display().to_string();
        for kind in ["crash", "tombstones"] {
            let input = dir.join(format!("{kind}.txt")).display().to_string();
            let said = run(
                self.start.dir,
                &ndk_stack,
                &["-sym", &libs_text, "-i", &input],
                None,
            )?;
            let _ = fs::write(
                dir.join(format!("{kind}-{name}-symbolised.txt")),
                said.said(),
            );
        }
        Ok(())
    }
}

/// A scratch folder, removed however its user ends.
struct Removed(PathBuf);

impl Drop for Removed {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The Android app started over on the emulator `serial` (`avd`): its
/// package manager waited for, the settings a cut-short run left put back,
/// then over the last green build and fresh.
fn android(start: &Start, serial: &str, avd: &str, built: &Path) -> Result<(), String> {
    let mut app = Android {
        start,
        serial,
        avd,
        installed: String::new(),
        installed_before: String::new(),
        pids_before_install: String::new(),
        pids_after_install: String::new(),
    };
    let app_id = start.app_id.as_str();
    devices::package_manager_up(start.dir, serial)?;
    // "Don't keep activities" off, as Android ships: a run cut short inside
    // a test that turns it on left it on, read at this boot.
    let finishing = app.adb(&[
        "shell",
        "settings",
        "get",
        "global",
        "always_finish_activities",
    ])?;
    if finishing.out.replace('\r', "").trim() == "1" {
        eprintln!(
            "{avd} booted with \"Don't keep activities\" on, a run cut short left it: on until a test turns it off"
        );
    }
    // The rotation, the display size, the font scale and bold text put back
    // as the image ships; the app taken off, since one signed by another
    // Mac's debug key refuses an install over it.
    for words in [
        &[
            "shell",
            "settings",
            "delete",
            "global",
            "always_finish_activities",
        ][..],
        &["shell", "settings", "put", "system", "user_rotation", "0"],
        &["shell", "wm", "density", "reset"],
        &["shell", "settings", "put", "system", "font_scale", "1.0"],
        &[
            "shell",
            "settings",
            "put",
            "secure",
            "font_weight_adjustment",
            "0",
        ],
        &["uninstall", app_id],
    ] {
        app.adb(words)?;
    }
    let mut usable = true;
    if let Some(earlier) = kept(&start.kept, "apk") {
        let own = app.install(&earlier).and_then(|()| app.watch(KEPT));
        usable = kept_usable(start, own)?;
        if usable {
            app.install(built)?;
            app.watch(OVER)?;
        }
        app.adb(&["uninstall", app_id])?;
    } else {
        started(start.dir, &format!("{KEPT}: none kept yet"));
    }
    app.install(built)?;
    drop_unusable(start, usable);
    // The settings' permissions granted, so no test meets Android's
    // question; the screen kept on.
    for grant in start.grants {
        app.must(&["shell", "pm", "grant", app_id, grant])?;
    }
    app.must(&["shell", "svc", "power", "stayon", "true"])?;
    app.watch(FRESH)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The process an Android crash buffer's line names, in each of the
    /// forms Android writes, and none from a line that names none: logcat's
    /// own columns are no process named.
    #[test]
    fn an_android_crashs_process_is_read_from_each_form_of_its_line() {
        for (line, pid) in [
            (
                "11-19 13:59:01.123  5678  5678 F libc    : Fatal signal 6 (SIGABRT), code -1 (SI_QUEUE) in tid 5678 (org.example.app), pid 5678 (org.example.app)",
                Some("5678"),
            ),
            (
                "11-19 13:59:01.456  9012  9012 F DEBUG   : pid: 4321, tid: 4321, name: org.example.app  >>> org.example.app <<<",
                Some("4321"),
            ),
            (
                "11-19 13:59:01.789  1234  1234 E AndroidRuntime: Process: org.example.app, PID: 1234",
                Some("1234"),
            ),
            (
                "11-19 13:59:01.789  1234  1234 E AndroidRuntime: FATAL EXCEPTION: main",
                None,
            ),
            (
                "11-19 13:59:01.789  1234  1234 E rapid 99: org.example.app",
                None,
            ),
            ("pid none, pid 7", Some("7")),
            ("Šćepan… org.example.app, pid 88 (ž)", Some("88")),
            ("ends with pid", None),
        ] {
            assert_eq!(crash_pid(line), pid, "{line}");
        }
    }

    /// The new build's two starts judge the lane; the kept build's own
    /// fall is said apart, never the lane's.
    #[test]
    fn the_starts_are_judged_by_the_new_builds_own_two() {
        let green = "the last green build: started\nover the last green build: started\nfresh install: started\n";
        assert_eq!(
            judged(green),
            Judged {
                failed: false,
                kept_fell: false
            }
        );
        assert_eq!(
            judged("the last green build: none kept yet\nfresh install: started\n"),
            Judged {
                failed: false,
                kept_fell: false
            }
        );
        assert_eq!(
            judged(
                "the last green build: crashed (x)\nover the last green build: started\nfresh install: started\n"
            ),
            Judged {
                failed: false,
                kept_fell: true
            }
        );
        for red in [
            "over the last green build: crashed (x; why-over-the-last-green-build/)\nfresh install: started\n",
            "fresh install: did not stay up (ids; why-fresh-install/)\n",
            "the last green build: none kept yet\n",
            "",
        ] {
            assert!(judged(red).failed, "{red}");
        }
    }

    #[test]
    fn an_ios_app_runs_where_launchctl_lists_it_with_a_pid() {
        let listed = "PID\tStatus\tLabel\n123\t0\tUIKitApplication:org.example.app[1a2b][rb-legacy]\n-\t0\tUIKitApplication:org.example.other[3c]\n";
        assert!(ios_running(listed, "org.example.app"));
        assert!(!ios_running(listed, "org.example.other"));
        assert!(!ios_running("", "org.example.app"));
    }

    #[test]
    fn an_android_app_is_resumed_where_its_activity_is() {
        let shown = "  mResumedActivity: ActivityRecord{1 u0 org.example.app/.MainActivity t9}\n";
        assert!(resumed(shown, "org.example.app"));
        assert!(!resumed(shown, "org.example"));
        assert!(!resumed(
            "  mLastPausedActivity: ActivityRecord{1 u0 org.example.app/.MainActivity t9}",
            "org.example.app"
        ));
    }

    #[test]
    fn a_kept_builds_kind_is_its_lane_without_its_system() {
        use super::super::table::tests::{LANES, app};
        static APPS: [crate::AppLane; 3] =
            [app("app-ios-27"), app("app-android-17"), app("app-ipad")];
        let lanes = Lanes {
            apps: &APPS,
            ..LANES
        };
        assert_eq!(kept_kind(&lanes, "app-ios-27"), "app-ios");
        assert_eq!(kept_kind(&lanes, "app-android-17"), "app-android");
        assert_eq!(kept_kind(&lanes, "app-ipad"), "app-ipad");
        assert_eq!(kept_kind(&lanes, "firefox-12"), "firefox-12");
    }

    #[test]
    fn the_kept_build_is_the_first_by_name_of_its_kind() {
        let at = std::env::temp_dir().join(format!("app-kept-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        fs::create_dir_all(&at).expect("a folder");
        assert_eq!(kept(&at, "apk"), None);
        for name in ["b.apk", "a.apk", "0.txt"] {
            fs::write(at.join(name), "").expect("written");
        }
        fs::create_dir_all(at.join("Shop.app")).expect("a bundle");
        assert_eq!(kept(&at, "apk"), Some(at.join("a.apk")));
        assert_eq!(kept(&at, "app"), Some(at.join("Shop.app")));
        assert_eq!(kept(&at.join("none"), "apk"), None);
        let _ = fs::remove_dir_all(&at);
    }

    /// A copy takes the last one's place whole, and one cut short leaves it.
    #[test]
    fn a_copy_that_fails_leaves_the_last_one() {
        let at = std::env::temp_dir().join(format!("app-copied-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        fs::create_dir_all(&at).expect("a folder");
        let folder = at.join("kept");
        for name in ["one.apk", "two.apk"] {
            fs::write(at.join(name), name).expect("written");
            assert_eq!(copied(&at.join(name), &folder), Ok(folder.join(name)));
        }
        assert!(!folder.join("one.apk").exists(), "the last one's left");
        assert!(copied(&at.join("none.apk"), &folder).is_err());
        assert_eq!(kept(&folder, "apk"), Some(folder.join("two.apk")));
        assert!(!at.join("kept.new").exists(), "a half copy left");
        let _ = fs::remove_dir_all(&at);
    }

    #[test]
    fn a_runs_why_folders_are_cleared() {
        let at = std::env::temp_dir().join(format!("app-clear-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        fs::create_dir_all(at.join("why-fresh-install")).expect("a folder");
        fs::create_dir_all(at.join("failures")).expect("a folder");
        fs::write(at.join("boot.txt"), "").expect("written");
        clear_why(&at);
        assert!(!at.join("why-fresh-install").exists());
        assert!(at.join("boot.txt").exists());
        assert!(at.join("failures").exists());
        let _ = fs::remove_dir_all(&at);
    }
}
