//! `app-for`: the Tauri app built for a run's site, never its config's own.
//!
//!   app-for config apple|android <address>   the merged config's path
//!   app-for android <address>                an APK for the emulators, its path
//!   app-for ios <address>                    the Simulators' app, its path
//!
//! With E2E_APP_RELEASE=1, a release build in the debug one's place, with
//! Tauri's `devtools` so a driver still reaches the webview (only a release
//! shows what R8 strips). The site in the app: a copy of the start page
//! (`offline/`) with its SITE, the CSP's connect-src and the site
//! capability's one address the run's, merged over the config for this
//! build alone (the CLI's `--config`); the project's files stay as they
//! are. Prints the path alone; the build's output goes to a log of its
//! own, shown only when it fails.

use std::{
    ffi::OsString,
    fs::{self, File},
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use crate::{Settings, Tauri, categories, git, lanes, nextest, steps, words};

const USAGE: &str =
    "usage: cargo xtask app-for config apple|android <address> | android <address> | ios <address>";

/// The build's profile: debug, or release with E2E_APP_RELEASE=1.
struct Profile {
    name: &'static str,
    flags: &'static [&'static str],
}

/// Whether the run builds the app's release (E2E_APP_RELEASE=1).
pub fn release() -> bool {
    std::env::var("E2E_APP_RELEASE").is_ok_and(|value| value == "1")
}

impl Profile {
    fn of_the_run() -> Self {
        if release() {
            Self {
                name: "release",
                flags: &["--features", "devtools"],
            }
        } else {
            Self {
                name: "debug",
                flags: &["--debug"],
            }
        }
    }
}

/// The word: the path printed (0), a failure said (1), a wrong call its
/// usage (2).
pub fn word(settings: &Settings, args: &[OsString]) -> u8 {
    let texts = words::texts(args).unwrap_or_default();
    let (Some(folder), Some(tauri)) = (settings.app, settings.tauri) else {
        return words::missing("app-for", "Tauri app", "app, tauri");
    };
    let root = match git::root_for("app-for") {
        Ok(root) => root,
        Err(code) => return code,
    };
    let here = root.join(folder);
    let (what, address) = match texts.as_slice() {
        ["config", "apple", address] => (Made::Config(Config::Apple), *address),
        ["config", "android", address] => (Made::Config(Config::Android), *address),
        ["ios", address] => (Made::App(Platform::Ios), *address),
        ["android", address] => (Made::App(Platform::Android), *address),
        _ => {
            eprintln!("{USAGE}");
            return 2;
        }
    };
    match made(&here, &tauri, what, address) {
        Ok(path) => {
            println!("{}", path.display());
            0
        }
        Err(Failed::Wrong(said)) => {
            eprintln!("shared-ci app-for: {said}");
            2
        }
        Err(Failed::Said(said)) => {
            eprintln!("shared-ci app-for: {said}");
            1
        }
        Err(Failed::Stopped) => steps::Outcome::Stopped.code(),
    }
}

/// What `app-for` makes for a run's site.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Made {
    Config(Config),
    App(Platform),
}

/// The merged config's platform.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Config {
    Apple,
    Android,
}

impl Config {
    fn name(self) -> &'static str {
        match self {
            Self::Apple => "apple",
            Self::Android => "android",
        }
    }
}

/// The app's platform.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Platform {
    Ios,
    Android,
}

impl Platform {
    /// Its name, `ios` or `android`.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Android => "android",
        }
    }
}

/// `what` made in the app's folder `here` for `address`: its path.
pub(crate) fn made(
    here: &Path,
    tauri: &Tauri,
    what: Made,
    address: &str,
) -> Result<PathBuf, Failed> {
    if !plain_address(address) {
        return Err(Failed::Wrong(format!(
            "{address} is no plain http(s) address"
        )));
    }
    match what {
        Made::Config(config) => site_config(here, tauri, config, address).map_err(Failed::Said),
        Made::App(Platform::Ios) => ios(here, tauri, address),
        Made::App(Platform::Android) => android(here, tauri, address),
    }
}

/// How a build ends when it gives no app.
pub(crate) enum Failed {
    /// A wrong call, said.
    Wrong(String),
    /// Why, said.
    Said(String),
    /// A TERM, an INT or a HUP stopped it.
    Stopped,
}

impl From<String> for Failed {
    fn from(said: String) -> Self {
        Self::Said(said)
    }
}

impl Failed {
    /// Its words, `lanes::STOPPED` where a stop ended it.
    pub(crate) fn said(self) -> String {
        match self {
            Self::Wrong(said) | Self::Said(said) => said,
            Self::Stopped => lanes::STOPPED.to_owned(),
        }
    }
}

/// This Mac's app bundle built in debug with the config `config`, its log
/// the app's `target/app-build-mac.log`.
pub(crate) fn mac_bundle(here: &Path, config: &Path) -> Result<(), String> {
    let mut build = cargo_tauri(here, &["build", "--debug", "--bundles", "app", "--config"]);
    build.arg(config);
    built(&here.join("target/app-build-mac.log"), &mut build).map_err(Failed::said)
}

/// An address safe in the start page's string: http(s), no quote, no
/// backslash, no space.
fn plain_address(address: &str) -> bool {
    (address.starts_with("http://") || address.starts_with("https://"))
        && !address
            .chars()
            .any(|c| c == '"' || c == '\\' || c.is_whitespace() || c.is_control())
}

/// The merged config for `platform` and `address`, written under the
/// app's target/.
fn site_config(
    here: &Path,
    tauri: &Tauri,
    platform: Config,
    address: &str,
) -> Result<PathBuf, String> {
    let platform = platform.name();
    let target = here.join("target");
    let start = target.join(format!("app-start-{platform}"));
    let config = target.join(format!("app-config-{platform}.json"));
    fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    if start.exists() {
        fs::remove_dir_all(&start).map_err(|e| format!("{}: {e}", start.display()))?;
    }
    copy_folder(&here.join("offline"), &start)?;
    let script = start.join("start.js");
    let site_set = with_site(&read(&script)?, address)
        .ok_or("the start page's SITE not found in offline/start.js")?;
    fs::write(&script, site_set).map_err(|e| format!("{}: {e}", script.display()))?;

    let conf = parse(&here.join("tauri.conf.json"))?;
    let csp = conf
        .pointer("/app/security/csp")
        .and_then(Value::as_str)
        .ok_or("tauri.conf.json: no app.security.csp")?;
    let mut security = json!({ "csp": with_connect_src(csp, address) });
    if let Some(capability) = tauri.capability {
        let mut capability_json = parse(&here.join(capability))?;
        let urls = capability_json
            .pointer_mut("/remote/urls")
            .ok_or_else(|| format!("{capability}: no remote.urls"))?;
        *urls = json!([address]);
        security["capabilities"] = json!([capability_json]);
    }
    let merged = json!({
        "build": { "frontendDist": start },
        "app": { "security": security },
    });
    fs::write(&config, merged.to_string()).map_err(|e| format!("{}: {e}", config.display()))?;
    Ok(config)
}

/// `start.js` with its `const SITE = "…";` the address; none where the
/// line is not there.
fn with_site(text: &str, address: &str) -> Option<String> {
    let opening = "const SITE = \"";
    let at = text.find(opening)? + opening.len();
    let close = text[at..].find("\";")?;
    if text[at..at + close].contains('\n') {
        return None;
    }
    Some(format!("{}{address}{}", &text[..at], &text[at + close..]))
}

/// The CSP with its connect-src the address alone, added where it has
/// none.
fn with_connect_src(csp: &str, address: &str) -> String {
    let mut found = false;
    let mut directives: Vec<String> = csp
        .split(';')
        .map(|directive| {
            if directive.trim_start().starts_with("connect-src ") {
                found = true;
                let lead = &directive[..directive.len() - directive.trim_start().len()];
                format!("{lead}connect-src {address}")
            } else {
                directive.to_owned()
            }
        })
        .collect();
    if !found {
        directives.push(format!(" connect-src {address}"));
    }
    directives.join(";")
}

/// The app's name for iOS: `tauri.ios.conf.json`'s productName where it
/// sets one, else `tauri.conf.json`'s.
fn ios_product_name(here: &Path) -> Result<String, String> {
    let ios = here.join("tauri.ios.conf.json");
    let named = |path: &Path| -> Result<Option<String>, String> {
        Ok(parse(path)?
            .get("productName")
            .and_then(Value::as_str)
            .map(str::to_owned))
    };
    if ios.is_file()
        && let Some(name) = named(&ios)?
    {
        return Ok(name);
    }
    named(&here.join("tauri.conf.json"))?
        .ok_or_else(|| "tauri.conf.json: no productName".to_owned())
}

/// The app's id, `tauri.conf.json`'s identifier, in the app's folder `here`.
pub fn identifier(here: &Path) -> Result<String, String> {
    parse(&here.join("tauri.conf.json"))?
        .get("identifier")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "tauri.conf.json: no identifier".to_owned())
}

/// The iOS app for the Simulators of Apple silicon, through the Tauri CLI
/// (xcodebuild alone fails: its build phase asks the CLI for the Rust side).
fn ios(here: &Path, tauri: &Tauri, address: &str) -> Result<PathBuf, Failed> {
    let config = site_config(here, tauri, Config::Apple, address)?;
    let profile = Profile::of_the_run();
    eprintln!("== building the iOS app ({}) for {address}", profile.name);
    let mut build = cargo_tauri(here, &["ios", "build"]);
    build
        .args(profile.flags)
        .args(["--target", "aarch64-sim", "--config"])
        .arg(&config);
    built(&here.join("target/app-build-ios.log"), &mut build)?;
    let name = ios_product_name(here)?;
    let app = here.join(format!("gen/apple/build/arm64-sim/{name}.app"));
    if !app.is_dir() {
        return Err(Failed::Said(format!("no app at {}", app.display())));
    }
    // A release's binary is stripped of the methods' names: its archive's
    // dSYM keeps the linked binary's symbols.
    let linked = if profile.name == "release" {
        dsym_binary(&here.join("gen/apple/build"), &name)?
    } else {
        app.join(&name)
    };
    let library = here.join(format!(
        "gen/apple/Externals/arm64/{}/libapp.a",
        profile.name
    ));
    match categories::check(&library, &linked) {
        Ok(()) => {}
        // An app with no categories has nothing to lose: said, not refused.
        Err(categories::Refusal::Empty(why)) => {
            eprintln!("shared-ci app-for: {why}, nothing to check");
        }
        Err(refusal) => {
            return Err(Failed::Said(format!(
                "{refusal}\nthe iPhone app's category methods not shown linked (above)"
            )));
        }
    }
    Ok(app)
}

/// The linked binary in the release archive's dSYM for the app `name`.
fn dsym_binary(build: &Path, name: &str) -> Result<PathBuf, String> {
    let inside = format!("dSYMs/{name}.app.dSYM/Contents/Resources/DWARF/{name}");
    fs::read_dir(build)
        .map_err(|e| format!("{}: {e}", build.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "xcarchive"))
        .map(|archive| archive.join(&inside))
        .find(|binary| binary.is_file())
        .ok_or_else(|| format!("no {inside} in an archive under {}", build.display()))
}

/// The Android APK for the emulators' arm64: the SDK shared CI's lanes use,
/// NDK_HOME or the SDK's newest NDK, and JAVA_HOME or the settings' Java.
fn android(here: &Path, tauri: &Tauri, address: &str) -> Result<PathBuf, Failed> {
    android_build(here, tauri, address)?;
    let profile = Profile::of_the_run();
    let outputs = here.join("gen/android/app/build/outputs/apk");
    let newest = |ending: String| {
        lanes::files_under(&outputs, |name| name.ends_with(ending.as_str()))
            .into_iter()
            .max_by_key(|(_, at)| *at)
            .map(|(path, _)| path)
    };
    if let Some(apk) = newest(format!("-{}.apk", profile.name)) {
        return Ok(apk);
    }
    // An unsigned APK never installs: the release needs a signing config.
    Err(Failed::Said(
        if newest(format!("-{}-unsigned.apk", profile.name)).is_some() {
            "the APK is unsigned, so no device installs it: sign the release with the debug key in gen/android/app/build.gradle.kts".to_owned()
        } else {
            "no APK under gen/android/app/build/outputs/apk".to_owned()
        },
    ))
}

/// The Android app built for `address` by Tauri's CLI, which also writes
/// wry's Kotlin into `gen/android` (its `generated/`, never committed).
pub(crate) fn android_build(here: &Path, tauri: &Tauri, address: &str) -> Result<(), Failed> {
    let config = site_config(here, tauri, Config::Android, address)?;
    let profile = Profile::of_the_run();
    let sdk = lanes::android_sdk();
    let ndk = lanes::android_ndk()?;
    let java = java_home(tauri.java);
    eprintln!(
        "== building the Android app ({}) for {address}",
        profile.name
    );
    let mut build = cargo_tauri(here, &["android", "build"]);
    build
        .args(profile.flags)
        .args(["--apk", "--target", "aarch64", "--config"])
        .arg(&config)
        .env("ANDROID_HOME", &sdk)
        .env("NDK_HOME", ndk)
        .env("JAVA_HOME", java);
    built(&here.join("target/app-build-android.log"), &mut build)
}

/// `cargo tauri <words>` in the app's folder, its own target (never a
/// CARGO_TARGET_DIR the caller set).
pub(crate) fn cargo_tauri(here: &Path, words: &[&str]) -> std::process::Command {
    let mut command = steps::command("cargo");
    command
        .arg("tauri")
        .args(words)
        .current_dir(here)
        .env_remove("CARGO_TARGET_DIR");
    command
}

/// The build run as a step (a TERM stops it), its output in `log`, shown
/// when it fails.
pub(crate) fn built(log: &Path, command: &mut std::process::Command) -> Result<(), Failed> {
    let out = File::create(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let err = out
        .try_clone()
        .map_err(|e| format!("{}: {e}", log.display()))?;
    command.stdout(out).stderr(err);
    let named = std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|word| word.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    match steps::run(command, None).map_err(|error| format!("{named} did not start: {error:#}"))? {
        steps::Outcome::Exited(status) if status.success() => Ok(()),
        steps::Outcome::Stopped => Err(Failed::Stopped),
        _ => Err(Failed::Said(format!(
            "{}{named} failed (its output above, and in {})",
            nextest::text_of(log).unwrap_or_default(),
            log.display()
        ))),
    }
}

/// The Java every Android build runs on: JAVA_HOME's, else `major`'s home
/// as `java_home` names it, or empty where it has none.
pub(crate) fn java_home(major: u32) -> String {
    if let Some(home) = lanes::set("JAVA_HOME") {
        return home;
    }
    steps::command("/usr/libexec/java_home")
        .args(["-v", &major.to_string()])
        .output()
        .ok()
        .filter(|found| found.status.success())
        .map(|found| String::from_utf8_lossy(&found.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// `from` copied into `to`, folders and all.
fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", from.display()))?;
        let (source, copy) = (entry.path(), to.join(entry.file_name()));
        if source.is_dir() {
            copy_folder(&source, &copy)?;
        } else {
            fs::copy(&source, &copy).map_err(|e| format!("{}: {e}", source.display()))?;
        }
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, String> {
    nextest::text_of(path).ok_or_else(|| format!("{}: unreadable", path.display()))
}

/// The JSON file at `path`.
pub(crate) fn parse(path: &Path) -> Result<Value, String> {
    serde_json::from_str(&read(path)?).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_page_takes_the_runs_site() {
        let text = "a\nconst SITE = \"https://example.org\";\nb\n";
        assert_eq!(
            with_site(text, "http://localhost:3124").as_deref(),
            Some("a\nconst SITE = \"http://localhost:3124\";\nb\n")
        );
        assert_eq!(with_site("const SITE = 1;", "x"), None);
        assert_eq!(with_site("const SITE = \"a\nb\";", "x"), None);
    }

    #[test]
    fn the_csp_connects_to_the_runs_site_alone() {
        let csp = "default-src 'none'; connect-src https://example.org; script-src 'self'";
        assert_eq!(
            with_connect_src(csp, "http://localhost:3124"),
            "default-src 'none'; connect-src http://localhost:3124; script-src 'self'"
        );
        assert_eq!(
            with_connect_src("default-src 'self'", "http://localhost:3124"),
            "default-src 'self'; connect-src http://localhost:3124"
        );
    }

    #[test]
    fn only_a_plain_http_address_goes_in_the_start_page() {
        assert!(plain_address("http://localhost:3124"));
        assert!(plain_address("https://example.org/x?y=1"));
        assert!(!plain_address("localhost:3124"));
        assert!(!plain_address("http://a\";alert(1);//"));
        assert!(!plain_address("http://a\\b"));
        assert!(!plain_address("http://a b"));
        assert!(!plain_address("http://a\nb"));
    }

    #[test]
    fn a_config_without_a_capability_merges_the_site_alone() {
        let at = std::env::temp_dir().join(format!("app-for-config-{}", std::process::id()));
        fs::create_dir_all(at.join("offline")).expect("made");
        fs::write(at.join("offline/start.js"), "const SITE = \"https://x\";\n").expect("written");
        fs::write(
            at.join("tauri.conf.json"),
            r#"{"app":{"security":{"csp":"connect-src https://x"}}}"#,
        )
        .expect("written");
        let tauri = Tauri {
            capability: None,
            java: 21,
            activity: ".MainActivity",
            grants: &[],
            screens: crate::Screens {
                simulators: &[],
                emulators: &[],
                mac: false,
            },
            units: crate::Units {
                ios: None,
                android: None,
            },
        };
        let config =
            site_config(&at, &tauri, Config::Android, "http://localhost:3124").expect("merged");
        let merged: Value = parse(&config).expect("JSON");
        assert_eq!(
            merged["app"]["security"],
            json!({ "csp": "connect-src http://localhost:3124" })
        );
        fs::write(at.join("offline/start.js"), "go();\n").expect("written");
        assert_eq!(
            site_config(&at, &tauri, Config::Android, "http://localhost:3124"),
            Err("the start page's SITE not found in offline/start.js".to_owned())
        );
        let _ = fs::remove_dir_all(&at);
    }

    #[test]
    fn the_ios_name_is_the_ios_configs_else_the_apps() {
        let at = std::env::temp_dir().join(format!("app-for-name-{}", std::process::id()));
        fs::create_dir_all(&at).expect("made");
        fs::write(at.join("tauri.conf.json"), r#"{"productName":"Shop"}"#).expect("written");
        assert_eq!(ios_product_name(&at), Ok("Shop".to_owned()));
        fs::write(at.join("tauri.ios.conf.json"), r#"{"bundle":{}}"#).expect("written");
        assert_eq!(ios_product_name(&at), Ok("Shop".to_owned()));
        fs::write(
            at.join("tauri.ios.conf.json"),
            r#"{"productName":"Shop iOS"}"#,
        )
        .expect("written");
        assert_eq!(ios_product_name(&at), Ok("Shop iOS".to_owned()));
        let _ = fs::remove_dir_all(&at);
    }

    #[test]
    fn the_apps_id_is_its_configs_identifier() {
        let at = std::env::temp_dir().join(format!("app-for-id-{}", std::process::id()));
        fs::create_dir_all(&at).expect("made");
        fs::write(
            at.join("tauri.conf.json"),
            r#"{"identifier":"org.example.shop"}"#,
        )
        .expect("written");
        assert_eq!(identifier(&at), Ok("org.example.shop".to_owned()));
        fs::write(at.join("tauri.conf.json"), "{}").expect("written");
        assert_eq!(
            identifier(&at),
            Err("tauri.conf.json: no identifier".to_owned())
        );
        let _ = fs::remove_dir_all(&at);
    }
}
