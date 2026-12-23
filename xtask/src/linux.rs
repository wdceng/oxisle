//! `linux`: the Linux app, built where it can be: inside a Docker box of
//! Ubuntu 22.04 (src-tauri/linux/Dockerfile), since Tauri's Linux bundlers
//! run only on Linux and the app links against Linux's WebKitGTK and GTK.
//! One AppImage, the program alone as the Mac's .app and Windows' .exe
//! are, copied out to src-tauri/target/linux/<arch>/. x86_64 by default,
//! most Linux desktops', emulated on an Apple-silicon Mac and slow for it;
//! LINUX_ARCH=aarch64 builds arm64 at full speed there. The box is built
//! on the first run and kept; the crates, the build's target folder and
//! Tauri's AppImage tools are kept in Docker volumes between runs. Docker
//! must be running.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// An architecture's Docker platform: x86_64 or aarch64, else `None`.
fn platform(arch: &str) -> Option<&'static str> {
    match arch {
        "x86_64" => Some("linux/amd64"),
        "aarch64" => Some("linux/arm64"),
        _ => None,
    }
}

/// The two Docker commands, each its heading and its arguments: the box
/// built, then the app built in it and copied out.
fn commands(app: &Path, arch: &str, platform: &str) -> [(String, Vec<String>); 2] {
    let image = format!("app-native-linux-build:{arch}");
    let app = app.display().to_string();
    let build_box = [
        "build",
        "--platform",
        platform,
        "-t",
        &image,
        &format!("{app}/linux"),
    ];
    // The crate's folder mounted as is; the build's target folder in a
    // volume, not on the mount, where cargo's fresh output was not yet
    // visible to the next rustc under Docker Desktop's file sharing ("can't
    // find crate" for a crate compiled a moment before, 2026-10-29); the
    // AppImage copied out at the end. Root inside the box: the bundler
    // keeps its downloaded tools under root's cache, where the box's
    // unpacked AppImage plugin goes first under the name the bundler looks
    // for, in a folder an architecture since its 2.11 (linux/Dockerfile).
    // The last build's AppImage goes first: a new version or name is a file
    // of its own beside it. Ctrl-C stops the build: tini as the box's
    // first process hands it to the whole group, sh, cargo and rustc.
    let inside = format!(
        "mkdir -p /root/.cache/tauri/linuxdeploy-plugin-appimage-{arch} && cp /opt/linuxdeploy-plugin-appimage.sh /root/.cache/tauri/linuxdeploy-plugin-appimage-{arch}/linuxdeploy-plugin-appimage.AppImage && cargo tauri build --bundles appimage && mkdir -p /app/target/linux/{arch} && rm -f /app/target/linux/{arch}/*.AppImage && cp /target/release/bundle/appimage/*.AppImage /app/target/linux/{arch}/"
    );
    let build_app = [
        "run",
        "--rm",
        "--init",
        "-e",
        "TINI_KILL_PROCESS_GROUP=1",
        "--platform",
        platform,
        "-v",
        &format!("{app}:/app"),
        "-v",
        &format!("app-native-cargo-{arch}:/usr/local/cargo/registry"),
        "-v",
        &format!("app-native-target-{arch}:/target"),
        "-v",
        &format!("app-native-tauri-cache-{arch}:/root/.cache/tauri"),
        "-e",
        "CARGO_TARGET_DIR=/target",
        &image,
        "sh",
        "-c",
        &inside,
    ];
    let owned = |args: &[&str]| args.iter().map(|arg| (*arg).to_string()).collect();
    [
        (format!("the build box, {image}"), owned(&build_box)),
        (format!("building the Linux app, {arch}"), owned(&build_app)),
    ]
}

/// The project's root, by git.
fn root() -> Option<PathBuf> {
    let out = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
}

/// `linux`: the AppImage built and named, or why not.
pub fn run(args: &[String]) -> ExitCode {
    if !args.is_empty() {
        eprintln!("usage: cargo xtask linux (LINUX_ARCH=aarch64 for arm64)");
        return ExitCode::from(2);
    }
    let arch = std::env::var("LINUX_ARCH").unwrap_or_else(|_| "x86_64".to_string());
    let Some(platform) = platform(&arch) else {
        eprintln!("LINUX_ARCH is x86_64 (the default) or aarch64");
        return ExitCode::from(2);
    };
    let Some(app) = root().map(|root| root.join("src-tauri")) else {
        eprintln!("cargo xtask linux: not in the project's repo");
        return ExitCode::from(2);
    };
    for (heading, docker) in commands(&app, &arch, platform) {
        println!("== {heading}");
        match Command::new("docker").args(&docker).status() {
            Ok(done) if done.success() => {}
            Ok(done) => {
                eprintln!("cargo xtask linux: {heading}: {done}");
                return ExitCode::FAILURE;
            }
            Err(e) => {
                eprintln!("cargo xtask linux: docker: {e} (is Docker running?)");
                return ExitCode::FAILURE;
            }
        }
    }
    let out = app.join("target/linux").join(&arch);
    println!("== the app: {}", out.display());
    let images: Vec<PathBuf> = fs::read_dir(&out)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "AppImage"))
                .collect()
        })
        .unwrap_or_default();
    if images.is_empty() {
        eprintln!("cargo xtask linux: no AppImage in {}", out.display());
        return ExitCode::FAILURE;
    }
    for image in images {
        let size = fs::metadata(&image).map(|meta| meta.len()).unwrap_or(0);
        println!("{}  {size} bytes", image.display());
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_architecture_is_x86_64_or_aarch64() {
        assert_eq!(platform("x86_64"), Some("linux/amd64"));
        assert_eq!(platform("aarch64"), Some("linux/arm64"));
        assert_eq!(platform("arm64"), None);
    }

    #[test]
    fn the_box_and_the_build_are_each_arch_s_own() {
        let [(_, build_box), (_, build_app)] =
            commands(Path::new("/repo/src-tauri"), "aarch64", "linux/arm64");
        assert_eq!(
            build_box,
            [
                "build",
                "--platform",
                "linux/arm64",
                "-t",
                "app-native-linux-build:aarch64",
                "/repo/src-tauri/linux",
            ]
        );
        assert!(build_app.starts_with(&[
            "run".to_string(),
            "--rm".to_string(),
            "--init".to_string()
        ]));
        for wanted in [
            "/repo/src-tauri:/app",
            "app-native-cargo-aarch64:/usr/local/cargo/registry",
            "app-native-target-aarch64:/target",
            "app-native-tauri-cache-aarch64:/root/.cache/tauri",
            "CARGO_TARGET_DIR=/target",
            "TINI_KILL_PROCESS_GROUP=1",
        ] {
            assert!(build_app.iter().any(|arg| arg == wanted), "{wanted}");
        }
        let inside = build_app.last().expect("the box's command");
        assert!(inside.contains("cargo tauri build --bundles appimage"));
        assert!(inside.contains(
            "/root/.cache/tauri/linuxdeploy-plugin-appimage-aarch64/linuxdeploy-plugin-appimage.AppImage"
        ));
        assert!(inside.contains("rm -f /app/target/linux/aarch64/*.AppImage && cp "));
        assert!(inside.ends_with("/app/target/linux/aarch64/"));
    }

    /// The Dockerfile puts the AppImage plugin where the build copies it
    /// from.
    #[test]
    fn the_box_has_the_plugin_the_build_copies() {
        let dockerfile = include_str!("../../src-tauri/linux/Dockerfile");
        assert!(dockerfile.contains("/opt/linuxdeploy-plugin-appimage.sh"));
    }
}
