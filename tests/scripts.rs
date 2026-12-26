//! The project's CI files' own rules: the app's sources, the shared copy
//! held to its pin, and the scan's own parts (its ports, buckets and pins,
//! held to shared CI's), `opaque` given an icon. The lanes, the apps'
//! lanes, the watcher's job, the site and the full run are shared CI's,
//! tested there. Nothing here starts
//! a site, a browser or a device. As an islands app on this stack tests its
//! own.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::OnceLock,
};

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Shared CI's binary, this project's xtask: the run's own (`CI_BIN`,
/// which a run gives its steps), else `cargo xtask bin`, once a process:
/// its path. The build behind a file lock, one process at a time: many
/// first builds at once into a missing target/xtask got one killed by
/// macOS (exit 137, no output).
fn ci_bin() -> &'static str {
    static BUILT: OnceLock<String> = OnceLock::new();
    BUILT.get_or_init(|| {
        if let Some(given) = std::env::var_os("CI_BIN").filter(|bin| Path::new(bin).is_file()) {
            return given.to_string_lossy().into_owned();
        }
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        fs::create_dir_all(&target).expect("target/ made");
        let lock = fs::File::create(target.join("xtask-bin.lock")).expect("the lock file opens");
        lock.lock().expect("the lock is taken");
        let built = Command::new("cargo")
            .args(["xtask", "bin"])
            .stdin(Stdio::null())
            .output()
            .expect("cargo runs");
        assert!(
            built.status.success(),
            "cargo xtask bin: {:?}\n{}{}",
            built.status,
            stdout(&built),
            stderr(&built)
        );
        stdout(&built).trim().to_string()
    })
}

/// git run in `folder`: what it printed.
fn git(folder: &Path, args: &[&str]) -> String {
    let done = Command::new("git")
        .args(args)
        .current_dir(folder)
        .output()
        .expect("git runs");
    assert!(done.status.success(), "git {args:?}: {}", stderr(&done));
    stdout(&done)
}

/// Every file outside the app's folder that the app's tests read
/// (`include_str!` leaving src-tauri/) is in the settings' `app_sources`
/// (xtask/src/main.rs), and the list names nothing they do not read.
#[test]
fn the_apps_sources_are_what_its_tests_read() {
    let settings = read("xtask/src/main.rs");
    let listed: std::collections::BTreeSet<String> = settings
        .split_once("app_sources: &[")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(list, _)| {
            list.split(',')
                .map(|word| word.trim().trim_matches('"'))
                .filter(|word| !word.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .expect("xtask/src/main.rs's app_sources");
    let app = fs::canonicalize("src-tauri").expect("src-tauri");
    let root = fs::canonicalize(".").expect("the root");
    let mut read_outside = std::collections::BTreeSet::new();
    let mut folders = vec![app.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).expect("a folder").flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if path.is_dir() {
                if !matches!(
                    name.to_str(),
                    Some("target" | "gen" | ".tauri" | "node_modules")
                ) {
                    folders.push(path);
                }
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let source = fs::read_to_string(&path).expect("Rust");
            // Wrapped by rustfmt too: `include_str!(` and the path on the
            // next line.
            for rest in source.split("include_str!(").skip(1) {
                let Some((relative, _)) = rest
                    .trim_start()
                    .strip_prefix('"')
                    .and_then(|rest| rest.split_once('"'))
                else {
                    continue;
                };
                let Ok(file) = fs::canonicalize(path.parent().expect("a folder").join(relative))
                else {
                    continue;
                };
                if !file.starts_with(&app) {
                    let inside = file.strip_prefix(&root).expect("inside the repo");
                    read_outside.insert(inside.to_string_lossy().into_owned());
                }
            }
        }
    }
    assert_eq!(listed, read_outside, "xtask/src/main.rs's app_sources");
}

/// ci/shared/ is shared CI's crate at the hash xtask/pin names, file for
/// file: its Cargo.toml, README.md and src/ (`cargo xtask pin` brings it), and a
/// tag the pin names is that hash: read from shared CI's repo where this
/// Mac has one (SHARED_CI_REPO, else ~/Developer/shared-ci). A project
/// made from the template has none: said, and passed.
#[test]
fn the_shared_copy_is_the_pinned_tree() {
    let pin = read("xtask/pin");
    let mut words = pin.split_whitespace();
    let hash = words.next().expect("xtask/pin's hash");
    let repo = std::env::var("SHARED_CI_REPO").unwrap_or_else(|_| {
        format!(
            "{}/Developer/shared-ci",
            std::env::var("HOME").expect("HOME")
        )
    });
    let repo = Path::new(&repo);
    if !repo.join(".git").exists() {
        eprintln!(
            "no shared CI repo at {}: ci/shared/ not compared with its pin",
            repo.display()
        );
        return;
    }
    if let Some(tag) = words.next() {
        let tagged = git(repo, &["rev-parse", &format!("refs/tags/{tag}^{{commit}}")]);
        assert_eq!(tagged.trim(), hash, "xtask/pin's tag {tag} is another hash");
    }
    let listed = git(
        repo,
        &[
            "ls-tree",
            "-r",
            "--name-only",
            hash,
            "Cargo.toml",
            "README.md",
            "src",
        ],
    );
    let pinned: std::collections::BTreeSet<&str> = listed.lines().collect();
    let mut copied = std::collections::BTreeSet::new();
    let mut folders = vec![PathBuf::from("ci/shared")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).expect("a folder").flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let inside = path.strip_prefix("ci/shared").expect("inside ci/shared");
                copied.insert(inside.to_string_lossy().into_owned());
            }
        }
    }
    let copied: std::collections::BTreeSet<&str> = copied.iter().map(String::as_str).collect();
    assert_eq!(copied, pinned, "ci/shared/'s files are not the pin's");
    for file in pinned {
        assert_eq!(
            read(&format!("ci/shared/{file}")),
            git(repo, &["show", &format!("{hash}:{file}")]),
            "ci/shared/{file} differs from the pin: bring it with cargo xtask pin"
        );
    }
}

/// Every lane's ports, its site's, Mailpit's two, its driver's and an iOS
/// app's WebDriverAgent's (shared CI's `lane-ports`, from the settings'
/// table), and the scan's three none of them: the scan beside a lane must
/// not stop at its ports, nor answer its tests.
#[test]
fn the_scans_ports_are_none_of_the_lanes() {
    let settings = read("xtask/src/main.rs");
    let table = settings
        .split_once("table: &[")
        .and_then(|(_, rest)| rest.split_once("],"))
        .expect("xtask/src/main.rs: the lanes' table")
        .0;
    let names: Vec<&str> = table
        .lines()
        .filter_map(|line| line.trim().strip_prefix("(\"")?.split_once('"'))
        .map(|(name, _)| name)
        .collect();
    assert!(names.len() > 10, "the lanes' table: {names:?}");
    let mut lanes = Vec::new();
    for name in names {
        let said = Command::new(ci_bin())
            .args(["lane-ports", name])
            .output()
            .expect("shared CI's binary runs");
        assert!(said.status.success(), "{name}: {}", stderr(&said));
        lanes.extend(
            stdout(&said)
                .split_whitespace()
                .map(|port| port.parse::<u16>().expect("a port")),
        );
    }
    // The scan's own part: an emulator's `port:` comes before it.
    let site: u16 = settings
        .split_once("scan: Some(Scan {")
        .and_then(|(_, scan)| {
            scan.lines()
                .find_map(|line| line.trim().strip_prefix("port: "))
        })
        .and_then(|rest| rest.strip_suffix(','))
        .and_then(|port| port.parse().ok())
        .expect("xtask/src/main.rs: the scan's `port: …,` line");
    let (smtp, web) = settings
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("pub const SCAN_MAIL: (u16, u16) = (")
        })
        .and_then(|rest| rest.strip_suffix(");"))
        .and_then(|pair| pair.split_once(", "))
        .and_then(|(smtp, web)| Some((smtp.parse().ok()?, web.parse().ok()?)))
        .expect("xtask/src/main.rs: the scan's mail, `SCAN_MAIL`");
    assert!(
        settings.contains("mail: SCAN_MAIL,"),
        "xtask/src/main.rs: the scan's `mail` is `SCAN_MAIL`, which sign-in reads"
    );
    for port in [site, smtp, web] {
        assert!(!lanes.contains(&port), "the scan's port {port} is a lane's");
    }
}

/// Each bucket the scan raises is one config/e2e.yaml reads, so a renamed
/// one cannot leave the attacks refused without a word.
#[test]
fn the_buckets_the_scan_raises_are_the_ones_the_site_reads() {
    let settings = read("xtask/src/main.rs");
    let config = read("config/e2e.yaml");
    let raised: Vec<&str> = settings
        .lines()
        .find_map(|line| line.trim().strip_prefix("raised: &["))
        .expect("xtask/src/main.rs: the scan's `raised`")
        .trim_end_matches("],")
        .split(", ")
        .map(|name| name.trim_matches('"'))
        .collect();
    assert_eq!(
        raised,
        ["E2E_RATE_BURST", "E2E_AUTH_BURST"],
        "the scan's raised buckets"
    );
    for name in raised {
        assert!(
            config.contains(&format!("get_env(name=\"{name}\"")),
            "config/e2e.yaml reads no {name}"
        );
    }
}

/// The scan counts the site's refusals by the line the cross-site layer
/// logs: the words shared CI's scan counts are the words the layer writes.
#[test]
fn the_scan_counts_the_refusals_by_the_layers_own_line() {
    let line = "\"cross-site post refused\"";
    assert!(
        read("ci/shared/src/scan.rs").contains(&format!("REFUSED_LINE: &str = {line};")),
        "shared CI's scan counts another line"
    );
    assert!(
        read("src/middleware/cross_site.rs").contains(&format!("{line});")),
        "the layer logs another line than the scan counts"
    );
}

/// A `const <name>: &str = "<value>";` of shared CI's scan: its value.
fn scan_const(name: &str) -> String {
    read("ci/shared/src/scan.rs")
        .lines()
        .find_map(|line| line.strip_prefix(&format!("const {name}: &str = \"")))
        .and_then(|rest| rest.strip_suffix("\";"))
        .unwrap_or_else(|| panic!("ci/shared/src/scan.rs: no {name}"))
        .to_string()
}

/// The scanners' pins written again in the docs, each the same as shared
/// CI's scan's: docs/prerequisites.md's pulls, image ids and templates'
/// tag, and security/README.md's versions.
#[test]
fn the_docs_name_the_scanners_shared_ci_pins() {
    let (zap, nuclei) = (scan_const("ZAP_IMAGE"), scan_const("NUCLEI_IMAGE"));
    let tag = scan_const("TEMPLATES_TAG");
    let prerequisites = read("docs/prerequisites.md");
    for image in [&zap, &nuclei] {
        let pull = format!("docker pull {image} ");
        assert!(
            prerequisites.contains(&pull),
            "docs/prerequisites.md: {pull}"
        );
        let digest = image.split_once("@sha256:").expect("a digest").1;
        let id = format!("`{}`", &digest[..12]);
        assert!(prerequisites.contains(&id), "docs/prerequisites.md: {id}");
    }
    for said in [
        format!("--branch {tag} "),
        format!("~/nuclei-templates-{tag} "),
        format!("prints `{tag}`"),
    ] {
        assert!(
            prerequisites.contains(&said),
            "docs/prerequisites.md: {said}"
        );
    }
    let version = |image: &str| -> String {
        image
            .split_once(':')
            .and_then(|(_, rest)| rest.split_once('@'))
            .expect("a tag before the digest")
            .0
            .to_string()
    };
    let said = format!(
        "ZAP {}, Nuclei {}, each by its digest, templates {tag},",
        version(&zap),
        version(&nuclei)
    );
    assert!(
        read("security/README.md").contains(&said),
        "security/README.md: {said}"
    );
}

/// The tests a release build of the app runs (xtask/src/main.rs, `RELEASE`,
/// `ANDROID_RELEASE`, `IOS_RELEASE`) are there by those names: one renamed
/// in e2e/tests alone would leave the release run without it, still green.
#[test]
fn the_release_lists_name_tests_that_exist() {
    let settings = read("xtask/src/main.rs");
    let names = |list: &str| -> Vec<String> {
        let (_, rest) = settings
            .split_once(&format!("const {list}: "))
            .unwrap_or_else(|| panic!("xtask/src/main.rs: no `{list}`"));
        let (body, _) = rest
            .split_once("= ")
            .and_then(|(_, rest)| rest.split_once("];"))
            .unwrap_or_else(|| panic!("xtask/src/main.rs: `{list}` no list"));
        // Between quotes, the shared ones (`RELEASE[0]`) in no quotes.
        body.split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect()
    };
    for (list, files) in [
        ("RELEASE", &["app.rs", "app_ios.rs"][..]),
        ("ANDROID_RELEASE", &["app.rs"]),
        ("IOS_RELEASE", &["app_ios.rs"]),
    ] {
        let names = names(list);
        assert!(!names.is_empty(), "{list}: no name read");
        for file in files {
            let tests = read(&format!("e2e/tests/{file}"));
            for name in &names {
                assert!(
                    tests.contains(&format!("fn {name}()")),
                    "{list}: no test `{name}` in e2e/tests/{file}"
                );
            }
        }
    }
}

/// `cargo xtask opaque` takes an icon's alpha channel out (IHDR's colour
/// type 6 to 2) and names a file it cannot read, exit 1, leaving it as it
/// was: the word the iPhone's icons go through (docs/development.md,
/// Icons), run here at every hash since xtask's own tests are not.
#[test]
fn the_opaque_word_takes_an_icons_alpha_out() {
    let folder = std::env::temp_dir().join(format!("scripts-opaque-{}", std::process::id()));
    fs::create_dir_all(&folder).expect("a scratch folder");
    let icon = folder.join("icon.png");
    fs::copy("public/favicon/favicon-32x32.png", &icon).expect("an icon with alpha");
    assert_eq!(fs::read(&icon).expect("the icon").get(25), Some(&6));
    let done = Command::new(ci_bin())
        .arg("opaque")
        .arg(&icon)
        .output()
        .expect("the word runs");
    assert!(done.status.success(), "{}", stderr(&done));
    assert_eq!(fs::read(&icon).expect("the icon").get(25), Some(&2));
    let broken = folder.join("broken.png");
    fs::write(&broken, "not a png").expect("a broken file");
    let refused = Command::new(ci_bin())
        .arg("opaque")
        .arg(&broken)
        .output()
        .expect("the word runs");
    let said = stderr(&refused);
    let kept = fs::read_to_string(&broken).expect("kept");
    fs::remove_dir_all(&folder).expect("cleaned");
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(said.contains("broken.png: not read"), "{said}");
    assert_eq!(kept, "not a png");
}
