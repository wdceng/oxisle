//! `dev [--lan]`: the watch loop, `cargo leptos watch [--split] -- start`,
//! this checkout's old loop stopped first: its server binary and
//! cargo-leptos alone, on the site's and the reload's ports of the root
//! Cargo.toml's Leptos metadata, never another program nor another
//! checkout's loop; `--lan` binds every
//! address (`BINDING=0.0.0.0`).

use std::{ffi::OsString, fs, os::unix::process::CommandExt, path::Path, thread, time::Duration};

use crate::{Settings, git, site, steps, words};

const USAGE: &str = "usage: cargo xtask dev [--lan]";

/// The word `dev`: 2 on a wrong call or missing settings, 1 where the
/// loop could not start; else this process becomes the loop.
pub fn word(settings: &Settings, rest: &[OsString]) -> u8 {
    let lan = match rest {
        [] => false,
        [flag] if flag == "--lan" => true,
        _ => {
            eprintln!("{USAGE}");
            return 2;
        }
    };
    let Some(release) = settings.release else {
        return words::missing("dev", "release", "release");
    };
    let root = match git::root_for("dev") {
        Ok(root) => root,
        Err(code) => return code,
    };
    let manifest = root.join("Cargo.toml");
    let Some((site_port, reload_port)) = fs::read_to_string(&manifest)
        .ok()
        .as_deref()
        .and_then(ports)
    else {
        eprintln!(
            "shared-ci dev: no site-addr and reload-port in {}",
            manifest.display()
        );
        return 2;
    };
    let ports = [site_port, reload_port];
    let old = stopped(&root, release.binary, &ports);
    if old > 0 {
        println!("shared-ci dev: the old loop stopped ({old} processes)");
    }
    if let Err(why) = freed(&ports) {
        eprintln!("shared-ci dev: {why}");
        return 1;
    }
    if steps::stopped() {
        return 130;
    }
    let mut watch = steps::command("cargo");
    watch.args(["leptos", "watch"]).current_dir(&root);
    if release.split {
        watch.arg("--split");
    }
    watch.args(["--", "start"]);
    if lan {
        watch.env("BINDING", "0.0.0.0");
    }
    let error = watch.exec();
    eprintln!("shared-ci dev: cargo leptos watch did not start: {error}");
    1
}

/// The site's port (`site-addr`'s) and the reload's (`reload-port`), the
/// first of each in a Cargo.toml's text.
fn ports(manifest: &str) -> Option<(u16, u16)> {
    let value = |key: &str| {
        manifest.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            // A comment after the value is not its own.
            let value = value.split('#').next().unwrap_or_default();
            (name.trim() == key).then(|| value.trim().trim_matches(['"', '\'']).to_owned())
        })
    };
    let site = value("site-addr")?.rsplit_once(':')?.1.parse().ok()?;
    let reload = value("reload-port")?.parse().ok()?;
    Some((site, reload))
}

/// The project's binary and cargo-leptos, by their exact names, on these
/// ports and working in this checkout, sent a TERM: how many. Another
/// checkout's loop on the same ports is left as it is.
fn stopped(root: &Path, binary: &str, ports: &[u16]) -> usize {
    let mut lsof = steps::command("lsof");
    lsof.arg("-t");
    for port in ports {
        lsof.args(["-i", &format!("tcp:{port}")]);
    }
    lsof.args([
        "-a",
        "-c",
        &format!("/^{binary}$/"),
        "-c",
        "/^cargo-leptos$/",
    ]);
    let Ok(out) = lsof.output() else {
        return 0;
    };
    let here = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let pids: Vec<u32> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .filter(|pid| steps::cwd_of(*pid).is_some_and(|cwd| cwd.starts_with(&here)))
        .collect();
    for pid in &pids {
        steps::term(*pid);
    }
    pids.len()
}

/// The ports free within 10 s (or a stop come), or the one still taken named.
fn freed(ports: &[u16]) -> Result<(), String> {
    for _ in 0..50 {
        if steps::stopped() || site::ports_free(ports).is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(200));
    }
    site::ports_free(ports).map_err(|why| format!("{why} (not this project's loop: left as it is)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ports_are_read_from_the_leptos_metadata() {
        let manifest = "[package]\nname = \"x\"\n\n[package.metadata.leptos]\noutput-name = \"x\"\nsite-addr = \"127.0.0.1:3100\"\nreload-port = 3109\n";
        assert_eq!(ports(manifest), Some((3100, 3109)));
        assert_eq!(
            ports("site-addr = '127.0.0.1:3100' # the site\nreload-port = 3109 # the reload\n"),
            Some((3100, 3109))
        );
        assert_eq!(ports("site-addr = \"127.0.0.1:3100\"\n"), None);
        assert_eq!(ports("[package]\nname = \"x\"\n"), None);
    }
}
