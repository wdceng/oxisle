//! `screens [--turn] [--http(s)://<address>]`: the app's pictures for the
//! stores on this Mac's devices (`tauri.screens`). The apps are built for
//! the site first, each in the `app-build` turn the app lanes take; then
//! one device at a time is booted if it is off, the app installed, opened
//! and photographed into the app's `target/screens/`, and the device shut
//! down again if this run booted it, before the next one starts. The
//! Simulators, the emulators, then this Mac's own app (`mac`, last; not
//! over ssh, where no Screen Recording permission can be asked for).
//!
//! Each picture is named by its device and how it stood:
//! `<device>-upright.png`, `<device>-sideways.png`, and on an emulator
//! `<device>-bottom.png` at the page's foot; the Mac's `macos-<w>x<h>.png`.
//! A device this Mac does not have is skipped; one found running is used
//! as it is and left running. Each device's claim on this Mac is held
//! while it is photographed; one another run holds (a lane of any repo)
//! is skipped, said with whose. The site is the dev loop's
//! (`config/development.yaml`'s `host`), unless one is given; it must
//! answer its health page with a success first. `SCREENS_WAIT` is the
//! longest wait for the site on a device, in seconds (60).

mod android;
mod ios;
mod mac;
mod remote;

use std::{
    ffi::OsString,
    fs,
    io::IsTerminal,
    net::ToSocketAddrs,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    Settings, Tauri,
    app_for::{self, Made, Platform},
    git, lanes,
    lanes::STOPPED,
    log, nextest, running, site, steps, words,
};

const USAGE: &str = "usage: cargo xtask screens [--turn] [--http(s)://<address>] [--on <host>] | --stop [--on <host>]";

/// The word's words: `--turn`, each Simulator's sideways picture too,
/// after a turn by hand; `--<address>`, the site, one a run; `--on
/// <host>`, the pictures taken on that Mac; `--stop`, this repo's run
/// stopped (there, with `--on`).
#[derive(Debug, PartialEq, Eq)]
struct Words {
    turn: bool,
    site: Option<String>,
    on: Option<String>,
    stop: bool,
}

fn words(given: &[&str]) -> Result<Words, String> {
    let mut words = Words {
        turn: false,
        site: None,
        on: None,
        stop: false,
    };
    let mut given = given.iter();
    while let Some(option) = given.next() {
        if *option == "--turn" {
            words.turn = true;
        } else if *option == "--stop" {
            words.stop = true;
        } else if *option == "--on" {
            let host = given.next().ok_or_else(|| USAGE.to_owned())?;
            if words.on.is_some() || host.starts_with('-') {
                return Err(USAGE.to_owned());
            }
            words.on = Some((*host).to_owned());
        } else if let Some(site) = option
            .strip_prefix("--")
            .filter(|site| site.starts_with("http://") || site.starts_with("https://"))
        {
            if words.site.is_some() {
                return Err(format!("one address a run; {USAGE}"));
            }
            words.site = Some(site.to_owned());
        } else {
            return Err(USAGE.to_owned());
        }
    }
    if words.stop && (words.turn || words.site.is_some()) {
        return Err(USAGE.to_owned());
    }
    Ok(words)
}

/// The dev loop's address, the development config's first `  host:`, its
/// `<%= get_env(name="X", default="N") %>` rendered with `env`.
fn dev_site(config: &str, env: impl Fn(&str) -> Option<String>) -> Option<String> {
    let line = config.lines().find(|line| line.starts_with("  host:"))?;
    let site = rendered(line["  host:".len()..].trim(), &env)?;
    let site = site.trim().trim_matches(|c| c == '"' || c == '\'');
    (!site.is_empty()).then(|| site.to_owned())
}

/// `text` with each `<%= get_env(…) %>` its variable's value, else its
/// default; none where an expression is another or has neither.
fn rendered(text: &str, env: &impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("<%=") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 3..];
        let end = after.find("%>")?;
        let inner = after[..end]
            .trim()
            .strip_prefix("get_env(")?
            .strip_suffix(')')?;
        let argument = |key: &str| {
            inner.split(',').find_map(|part| {
                let (named, value) = part.split_once('=')?;
                (named.trim() == key).then(|| value.trim().trim_matches('"').to_owned())
            })
        };
        let name = argument("name")?;
        let value = env(&name)
            .filter(|value| !value.is_empty())
            .or_else(|| argument("default"))?;
        out.push_str(&value);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Some(out)
}

/// The site's host with its port, and the port, said or the scheme's.
fn host_and_port(site: &str) -> (String, u16) {
    let host = site.split_once("://").map_or(site, |(_, rest)| rest);
    let host = host.split('/').next().unwrap_or_default().to_owned();
    let said = host
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse::<u16>().ok());
    let port = said.unwrap_or(if site.starts_with("https://") {
        443
    } else {
        80
    });
    (host, port)
}

/// The site and its host as an emulator reaches them: a `.local` name
/// `resolve`d to its IPv4 address on this Mac, since the emulator asks DNS
/// servers that know nothing of multicast DNS; iOS keeps the name, App
/// Transport Security refusing a bare address.
fn android_address(
    site: &str,
    host: &str,
    resolve: impl Fn(&str) -> Option<String>,
) -> Result<(String, String), String> {
    let name = host.split(':').next().unwrap_or_default();
    if !name.ends_with(".local") {
        return Ok((site.to_owned(), host.to_owned()));
    }
    let ip = resolve(name).ok_or_else(|| format!("{name} does not resolve on this Mac"))?;
    Ok((site.replacen(name, &ip, 1), host.replacen(name, &ip, 1)))
}

/// A name's first IPv4 address on this Mac.
fn ipv4_of(name: &str) -> Option<String> {
    (name, 0)
        .to_socket_addrs()
        .ok()?
        .find(std::net::SocketAddr::is_ipv4)
        .map(|found| found.ip().to_string())
}

/// A PNG's width and height, from its header.
fn png_dimensions(bytes: &[u8]) -> Option<(u64, u64)> {
    if bytes.get(..8)? != b"\x89PNG\r\n\x1a\n" || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let number = |at: usize| -> Option<u64> {
        Some(u64::from(u32::from_be_bytes(
            bytes.get(at..at + 4)?.try_into().ok()?,
        )))
    };
    Some((number(16)?, number(20)?))
}

/// The PNG at `path`'s width and height.
fn png_size(path: &str) -> Result<(u64, u64), String> {
    let bytes = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    png_dimensions(&bytes).ok_or_else(|| format!("{path}: not a PNG"))
}

/// A picture moved to the name of how the device stood, read from its own
/// width and height: `<at>-upright.png` or `<at>-sideways.png`; dropped
/// where that picture is taken already (a turn asked for and not made).
fn by_position(picture: &str, at: &str) -> Result<(), String> {
    let (width, height) = png_size(picture)?;
    let stood = if height >= width {
        "upright"
    } else {
        "sideways"
    };
    let named = format!("{at}-{stood}.png");
    if Path::new(&named).exists() {
        println!("   not turned: {named} taken already");
        let _ = fs::remove_file(picture);
        return Ok(());
    }
    fs::rename(picture, &named).map_err(|error| format!("{named}: {error}"))
}

/// One run of the pictures.
struct Run<'a> {
    /// The repo's root, where the turns' locks are.
    root: PathBuf,
    /// The app's folder.
    here: PathBuf,
    /// The pictures' folder.
    out: PathBuf,
    /// The commands' output files and the emulator's log.
    work: PathBuf,
    tauri: &'a Tauri,
    site: String,
    android_site: String,
    android_host: String,
    site_port: u16,
    /// The longest wait for the site on a device, in seconds.
    wait: u64,
    turn: bool,
    app_id: String,
    /// tauri.conf.json's productName.
    name: String,
}

impl Run<'_> {
    /// `program` run as a step, a stop ending it.
    fn run(&self, program: &str, args: &[&str]) -> Result<lanes::Ran, String> {
        lanes::run(&self.work, program, args, None)
    }

    /// `run` whose failure stops the pictures with `what` and its last line.
    fn must(&self, program: &str, args: &[&str], what: &str) -> Result<lanes::Ran, String> {
        let ran = self.run(program, args)?;
        if ran.ok {
            Ok(ran)
        } else {
            Err(format!("{what}: {}", lanes::last_lines(&ran.said(), 1)))
        }
    }

    fn pause(&self, seconds: u64) -> Result<(), String> {
        lanes::pause(Duration::from_secs(seconds))
    }

    /// The local time as `log show --start` reads it.
    fn now(&self) -> Result<String, String> {
        log::date("+%Y-%m-%d %H:%M:%S").map_err(|error| format!("{error:#}"))
    }

    /// The app built for `address` on `platform` in the `app-build` turn
    /// the app lanes take, copied into `target/screens-built/<platform>`
    /// before the turn is let go: the copy's path.
    fn built(&self, platform: Platform, address: &str) -> Result<PathBuf, String> {
        let folder = self.here.join("target/screens-built").join(platform.name());
        lanes::built_in_turn(&self.root, &folder, || {
            app_for::made(&self.here, self.tauri, Made::App(platform), address)
                .map_err(app_for::Failed::said)
        })
    }
}

/// The word: 0 the pictures taken, 1 refused, 2 a wrong call or no Tauri
/// app, 130 stopped.
pub fn word(settings: &Settings, args: &[OsString]) -> u8 {
    let Some(given) = words::texts(args) else {
        eprintln!("{USAGE}");
        return 2;
    };
    let words = match words(&given) {
        Ok(words) => words,
        Err(said) => {
            eprintln!("{said}");
            return 2;
        }
    };
    if words.turn && !std::io::stdin().is_terminal() {
        eprintln!("shared-ci screens: --turn waits for a turn by hand: run it in a terminal");
        return 2;
    }
    let (Some(folder), Some(tauri)) = (settings.app, settings.tauri) else {
        eprintln!("shared-ci screens: no Tauri app in the settings (app, tauri)");
        return 2;
    };
    let root = match git::root_for("screens") {
        Ok(root) => root,
        Err(code) => return code,
    };
    if words.stop {
        let stopped = match &words.on {
            Some(on) => remote::stopped(&root, on),
            None => stopped_here(&root),
        };
        return stopped.unwrap_or_else(|said| {
            eprintln!("shared-ci screens: {said}");
            1
        });
    }
    if let Err(error) = steps::watch_signals() {
        eprintln!("shared-ci screens: {error:#}");
        return 1;
    }
    if let Some(on) = &words.on {
        // The run here holds the word's lock too, so a stop here finds it.
        let taken = running::take_alone(&root, "screens", std::process::id()).and_then(|_held| {
            site_for(&root, words.site.as_deref())
                .and_then(|site| remote::screens(&root, folder, on, &site, words.turn))
        });
        return match taken {
            Ok(code) => code,
            Err(said) if said == STOPPED || steps::stopped() => 130,
            Err(said) => {
                eprintln!("shared-ci screens: {said}");
                1
            }
        };
    }
    match pictures(settings, &root, folder, &tauri, words) {
        Ok(()) => 0,
        Err(said) if said == STOPPED || steps::stopped() => 130,
        Err(said) => {
            eprintln!("shared-ci screens: {said}");
            1
        }
    }
}

/// How long a stopped run is given to shut down what it booted, in
/// seconds, unless `SCREENS_STOPPING` says.
const STOPPING: u64 = 120;

/// This repo's run stopped: a TERM to it alone, so it ends its steps and
/// shuts down the devices it booted as a stop does, no other repo's
/// touched; its process tree sent a TERM where it has not ended in
/// `STOPPING`.
fn stopped_here(root: &Path) -> Result<u8, String> {
    let Some(pid) = running::alone_holder(root, "screens") else {
        println!("shared-ci screens: none running in this repo");
        return Ok(0);
    };
    steps::term(pid);
    let stopping = lanes::set("SCREENS_STOPPING")
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(STOPPING);
    let end = std::time::Instant::now() + Duration::from_secs(stopping);
    while running::alone_holder(root, "screens").is_some() {
        if std::time::Instant::now() >= end {
            steps::stop_tree(pid);
            return Err(format!(
                "the run (pid {pid}) did not end in {stopping} s: its processes sent a TERM"
            ));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    println!("shared-ci screens: the run (pid {pid}) stopped");
    Ok(0)
}

/// The site as another Mac reaches it: the one given, else the dev loop's
/// with a local host this Mac's `.local` name.
fn site_for(root: &Path, given: Option<&str>) -> Result<String, String> {
    if let Some(site) = given {
        return Ok(site.to_owned());
    }
    let config = root.join("config/development.yaml");
    let site = dev_site(&nextest::text_of(&config).unwrap_or_default(), lanes::set)
        .ok_or_else(|| format!("{}: no host ({USAGE})", config.display()))?;
    let name = steps::command("scutil")
        .args(["--get", "LocalHostName"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|name| !name.is_empty())
        .ok_or("this Mac's LocalHostName not read (scutil)")?;
    Ok(seen_from_afar(&site, &name))
}

/// `site` with a host only this Mac answers to (`localhost`, a loopback
/// or any address) named by `name.local`.
fn seen_from_afar(site: &str, name: &str) -> String {
    let (scheme, rest) = site.split_once("://").unwrap_or(("http", site));
    let (host, path) = rest
        .split_once('/')
        .map_or((rest, ""), |(host, path)| (host, path));
    let (bare, port) = host
        .rsplit_once(':')
        .filter(|(_, port)| port.parse::<u16>().is_ok())
        .map_or((host, String::new()), |(bare, port)| {
            (bare, format!(":{port}"))
        });
    if !matches!(bare, "localhost" | "127.0.0.1" | "0.0.0.0" | "[::1]") {
        return site.to_owned();
    }
    let path = if path.is_empty() {
        String::new()
    } else {
        format!("/{path}")
    };
    format!("{scheme}://{name}.local{port}{path}")
}

/// A string of tauri.conf.json's top.
fn conf_text(conf: &serde_json::Value, key: &str) -> Result<String, String> {
    conf.get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("tauri.conf.json: no {key}"))
}

/// `device`'s claim, held while the pictures use it; none where another
/// run holds it (never waited for), said with whose.
fn device_claimed(root: &Path, device: &lanes::Given, shown: &str) -> Option<lanes::Claim> {
    match lanes::take_claim(device, &lanes::holder(root, "screens")) {
        Ok(claim) => Some(claim),
        Err(said) => {
            println!("== {shown}: {said}, skipped");
            None
        }
    }
}

/// The pictures, the word's one job.
fn pictures(
    settings: &Settings,
    root: &Path,
    folder: &str,
    tauri: &Tauri,
    words: Words,
) -> Result<(), String> {
    // Its own lock, apart from the lanes': a lane and its site build go on.
    let _held = running::take_alone(root, "screens", std::process::id())?;
    lanes::raise_open_files();
    let here = root.join(folder);
    let conf = app_for::parse(&here.join("tauri.conf.json"))?;
    let site = match words.site {
        Some(site) => site,
        None => {
            let config = root.join("config/development.yaml");
            dev_site(&nextest::text_of(&config).unwrap_or_default(), lanes::set)
                .ok_or_else(|| format!("{}: no host ({USAGE})", config.display()))?
        }
    };
    let site = site.trim_end_matches('/').to_owned();
    if !(site.starts_with("http://") || site.starts_with("https://")) {
        return Err(format!("{site} is no http(s) address ({USAGE})"));
    }
    let (host, site_port) = host_and_port(&site);
    let (android_site, android_host) = android_address(&site, &host, ipv4_of)?;
    let work = here.join("target/screens-work");
    fs::create_dir_all(&work).map_err(|error| format!("{}: {error}", work.display()))?;
    // The site answering before anything is built.
    let health = settings.site.map_or("/up", |site| site.health);
    for address in [&site, &android_site] {
        if !site::answers(address, health) {
            return Err(format!(
                "{address}{health} does not answer: is the dev loop running? ({USAGE})"
            ));
        }
    }
    println!("== the site: {site}");
    if android_site != site {
        println!("== the site on Android: {android_site}");
    }
    let run = Run {
        root: root.to_path_buf(),
        out: here.join("target/screens"),
        work,
        tauri,
        site,
        android_site,
        android_host,
        site_port,
        wait: lanes::set("SCREENS_WAIT")
            .and_then(|wait| wait.parse().ok())
            .unwrap_or(60),
        turn: words.turn,
        app_id: conf_text(&conf, "identifier")?,
        name: conf_text(&conf, "productName")?,
        here,
    };
    let _ = fs::remove_dir_all(&run.out);
    fs::create_dir_all(&run.out).map_err(|error| format!("{}: {error}", run.out.display()))?;

    // Which of the devices this Mac has, so a platform with none is not built.
    let screens = tauri.screens;
    let listed = if screens.simulators.is_empty() {
        String::new()
    } else {
        ios::listed(&run)?
    };
    let has_simulators = screens
        .simulators
        .iter()
        .any(|name| lanes::newest_simulator(&listed, name).is_some());
    let mut has_emulators = false;
    for (avd, _) in screens.emulators {
        has_emulators |= lanes::avd_exists(avd)?;
    }
    let over_ssh = lanes::set("SSH_CONNECTION").is_some();
    if screens.mac && over_ssh {
        println!("== the Mac's app: skipped over ssh, no Screen Recording permission to ask for");
    }
    // The Mac's app read from its config before any device, so a gap in it
    // fails now rather than after them.
    let mac_app = if screens.mac && !over_ssh {
        Some(mac::MacApp::of(&conf)?)
    } else {
        None
    };
    if !has_simulators && !has_emulators && mac_app.is_none() {
        return Err("none of the settings' devices is on this Mac (tauri.screens)".to_owned());
    }

    let app = if has_simulators {
        Some(run.built(Platform::Ios, &run.site)?)
    } else {
        None
    };
    let apk = if has_emulators {
        Some(run.built(Platform::Android, &run.android_site)?)
    } else {
        None
    };
    if let Some(app) = &app {
        for name in screens.simulators {
            let device = lanes::Given::Simulator((*name).to_owned());
            if let Some(_claim) = device_claimed(root, &device, name) {
                ios::on_simulator(&run, name, app)?;
            }
        }
    }
    if let Some(apk) = &apk {
        for (avd, port) in screens.emulators {
            let device = lanes::Given::Emulator {
                avd: (*avd).to_owned(),
                port: *port,
            };
            if let Some(_claim) = device_claimed(root, &device, avd) {
                android::on_emulator(&run, avd, *port, apk)?;
            }
        }
    }
    if let Some(mac_app) = &mac_app {
        mac::on_mac(&run, mac_app)?;
    }
    println!("== the pictures: {}", run.out.display());
    steps::quiet("open", &[&run.out.display().to_string()]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_words_are_a_turn_and_one_address() {
        assert_eq!(
            words(&["--turn", "--https://example.org"]),
            Ok(Words {
                turn: true,
                site: Some("https://example.org".to_owned()),
                on: None,
                stop: false
            })
        );
        assert_eq!(
            words(&[]),
            Ok(Words {
                turn: false,
                site: None,
                on: None,
                stop: false
            })
        );
        assert_eq!(
            words(&["--on", "m1", "--turn"]),
            Ok(Words {
                turn: true,
                site: None,
                on: Some("m1".to_owned()),
                stop: false
            })
        );
        assert_eq!(
            words(&["--stop", "--on", "m1"]),
            Ok(Words {
                turn: false,
                site: None,
                on: Some("m1".to_owned()),
                stop: true
            })
        );
        assert!(words(&["--stop", "--turn"]).is_err());
        assert!(words(&["--stop", "--http://a"]).is_err());
        assert!(words(&["--on"]).is_err());
        assert_eq!(
            seen_from_afar("http://localhost:3100", "MacBook-Pro"),
            "http://MacBook-Pro.local:3100"
        );
        assert_eq!(
            seen_from_afar("http://127.0.0.1:3100/start", "M5"),
            "http://M5.local:3100/start"
        );
        assert_eq!(
            seen_from_afar("https://dev.example.org", "M5"),
            "https://dev.example.org"
        );
        assert!(words(&["--on", "--turn"]).is_err());
        assert!(words(&["--on", "m1", "--on", "m5"]).is_err());
        assert!(
            words(&["--http://a", "--http://b"]).is_err_and(|said| said.starts_with("one address"))
        );
        assert_eq!(words(&["--ftp://a"]), Err(USAGE.to_owned()));
        assert!(words(&["turn"]).is_err());
    }

    #[test]
    fn the_dev_loops_address_is_the_configs_host() {
        let none = |_: &str| None;
        let config = "server:\n  port: 3100\n  host: http://shop.local:3100\n";
        assert_eq!(
            dev_site(config, none).as_deref(),
            Some("http://shop.local:3100")
        );
        assert_eq!(dev_site("server:\n    host: x\n", none), None);
    }

    /// A Tera port in the host is its variable's value, else its default.
    #[test]
    fn the_hosts_port_variable_is_rendered() {
        let config =
            "server:\n  host: http://localhost:<%= get_env(name=\"PORT\", default=\"3010\") %>\n";
        assert_eq!(
            dev_site(config, |_| None).as_deref(),
            Some("http://localhost:3010")
        );
        let set = |name: &str| (name == "PORT").then(|| "4100".to_owned());
        assert_eq!(
            dev_site(config, set).as_deref(),
            Some("http://localhost:4100")
        );
        let empty = |_: &str| Some(String::new());
        assert_eq!(
            dev_site(config, empty).as_deref(),
            Some("http://localhost:3010")
        );
        let no_default = "  host: http://localhost:<%= get_env(name=\"PORT\") %>\n";
        assert_eq!(dev_site(no_default, |_| None), None);
        assert_eq!(dev_site("  host: http://<%= other() %>\n", |_| None), None);
        assert_eq!(dev_site("  host: http://<%= get_env(\n", |_| None), None);
    }

    #[test]
    fn a_sites_port_is_its_own_or_its_schemes() {
        assert_eq!(
            host_and_port("http://shop.local:3100"),
            ("shop.local:3100".to_owned(), 3100)
        );
        assert_eq!(
            host_and_port("https://example.org/x"),
            ("example.org".to_owned(), 443)
        );
        assert_eq!(
            host_and_port("http://localhost"),
            ("localhost".to_owned(), 80)
        );
    }

    /// A `.local` name is its address on Android; any other name stays.
    #[test]
    fn a_local_name_is_its_address_on_android() {
        let resolve = |name: &str| (name == "shop.local").then(|| "192.0.2.7".to_owned());
        assert_eq!(
            android_address("http://shop.local:3100", "shop.local:3100", resolve),
            Ok((
                "http://192.0.2.7:3100".to_owned(),
                "192.0.2.7:3100".to_owned()
            ))
        );
        assert_eq!(
            android_address("https://example.org", "example.org", resolve),
            Ok(("https://example.org".to_owned(), "example.org".to_owned()))
        );
        assert_eq!(
            android_address("http://gone.local", "gone.local", resolve),
            Err("gone.local does not resolve on this Mac".to_owned())
        );
    }

    /// A PNG header of `width` by `height`.
    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend_from_slice(&width.to_be_bytes());
        png.extend_from_slice(&height.to_be_bytes());
        png
    }

    #[test]
    fn a_pngs_size_is_read_from_its_header() {
        let png = png(1206, 2622);
        assert_eq!(png_dimensions(&png), Some((1206, 2622)));
        assert_eq!(png_dimensions(b"GIF89a"), None);
        assert_eq!(png_dimensions(&png[..20]), None);
    }

    /// A picture is named by how the device stood; a second of the same
    /// position, a turn not made, is dropped and the first kept.
    #[test]
    fn a_picture_is_named_by_its_position_and_a_turn_not_made_dropped() {
        let at = std::env::temp_dir().join(format!("screens-position-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        fs::create_dir_all(&at).expect("a folder");
        let device = at.join("phone").display().to_string();
        let shot = at.join("shot.png").display().to_string();
        fs::write(&shot, png(40, 80)).expect("written");
        by_position(&shot, &device).expect("named");
        assert!(at.join("phone-upright.png").is_file());
        fs::write(&shot, png(40, 81)).expect("written");
        by_position(&shot, &device).expect("dropped");
        assert!(!Path::new(&shot).exists());
        assert_eq!(png_size(&format!("{device}-upright.png")), Ok((40, 80)));
        fs::write(&shot, png(80, 40)).expect("written");
        by_position(&shot, &device).expect("named");
        assert!(at.join("phone-sideways.png").is_file());
        fs::write(&shot, b"GIF89a").expect("written");
        assert!(by_position(&shot, &device).is_err());
        let _ = fs::remove_dir_all(&at);
    }
}
