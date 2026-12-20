//! The hand-written scripts' own rules, run: `e2e/apps.sh`'s refusal of an
//! app lane on another system, its failed build, its emulator's crash and
//! its stops, the scripts' target folder, the watcher's job, the shared
//! copy held to its pin, and the scan's own parts (its ports, buckets and
//! pins, held to shared CI's), read by running the scripts' own lines in
//! bash. The browser lanes, the site and the full run are shared CI's,
//! tested there. Nothing here starts a site, a browser or a device. As an
//! islands app on this stack tests its own.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::OnceLock,
    time::{Duration, SystemTime},
};

/// A bash 4.4 or newer, as the scripts need (Homebrew's on the Macs): the
/// first of the usual places that is one.
fn bash() -> &'static str {
    static FOUND: OnceLock<&'static str> = OnceLock::new();
    FOUND.get_or_init(|| {
        [
            "/opt/homebrew/bin/bash",
            "/usr/local/bin/bash",
            "/usr/bin/bash",
            "bash",
        ]
        .into_iter()
        .find(|candidate| {
            Command::new(candidate)
                .args(["-c", "((BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1] >= 404))"])
                .status()
                .is_ok_and(|status| status.success())
        })
        .expect("a bash 4.4 or newer (Homebrew's, docs/prerequisites.md)")
    })
}

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The text of the shell function `name` in `path`: its first line
/// `name() {` through the first line that is `}` alone.
fn function(path: &str, name: &str) -> String {
    let text = read(path);
    let opening = format!("{name}() {{");
    let mut body = String::new();
    for line in text.lines().skip_while(|line| *line != opening) {
        body.push_str(line);
        body.push('\n');
        if line == "}" {
            break;
        }
    }
    assert!(body.ends_with("}\n"), "{path}: no function {name}");
    body
}

/// `script` run by bash under the scripts' own `set -euo pipefail`, its
/// arguments `$1`, `$2`…, `env` added.
fn run(script: &str, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(bash());
    command
        .arg("-c")
        .arg(format!("set -euo pipefail\n{script}"))
        .arg("bash")
        .args(args)
        .stdin(Stdio::null());
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("bash runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A folder of the test's own under the system's temporary one, removed
/// when it goes.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("starter-scripts-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn str(&self) -> &str {
        self.0.to_str().expect("a temporary folder in UTF-8")
    }

    /// `relative` written under the folder, its folders made.
    fn write(&self, relative: &str, contents: &str) -> PathBuf {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap_or_else(|e| panic!("{}: {e}", parent.display()));
        }
        fs::write(&path, contents).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        path
    }

    /// `relative` written under the folder as a program anyone may run.
    fn executable(&self, relative: &str, contents: &str) -> PathBuf {
        let path = self.write(relative, contents);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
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

/// A copy of apps.sh run with `args` by `shell`, in a folder of its own.
fn apps_sh(scratch: &Scratch, shell: &str, args: &[&str]) -> Output {
    scratch.write("e2e/apps.sh", &read("e2e/apps.sh"));
    Command::new(shell)
        .arg(scratch.path().join("e2e/apps.sh"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("the copy of apps.sh runs")
}

/// An app's lane named for a system other than its platform's newest
/// (`app_systems`), or no app's lane at all, stops with exit 2 and the
/// apps' lanes, before anything is built or started: an older system is
/// tested again only at go-live.
#[test]
fn an_app_lane_on_another_system_is_refused_with_the_apps_lanes() {
    let scratch = Scratch::new("app-system");
    for lane in [
        "app-android-16",
        "app-ios-26",
        "app-ipad-28",
        "app-ios",
        "app-iphone-27",
        "chrome",
    ] {
        let refused = apps_sh(&scratch, bash(), &[lane]);
        assert_eq!(
            refused.status.code(),
            Some(2),
            "{lane}: {}",
            stderr(&refused)
        );
        assert!(
            stderr(&refused).contains(&format!(
                "no app lane {lane}: the apps' lanes are app-android-17 app-ios-27 app-ipad-27"
            )),
            "{lane}: {}",
            stderr(&refused)
        );
        assert!(
            !scratch.path().join("target").exists(),
            "{lane}: something started before the refusal"
        );
    }
}

/// The apps' lanes in apps.sh are the ones the settings give its own
/// command (xtask/src/main.rs, `APPS`), so a new major renames both.
#[test]
fn the_apps_lanes_are_the_settings_own() {
    let settings = read("xtask/src/main.rs");
    let listed = settings
        .lines()
        .find_map(|line| line.strip_prefix("const APPS: &[&str] = &["))
        .and_then(|rest| rest.strip_suffix("];"))
        .expect("xtask/src/main.rs: APPS")
        .split(", ")
        .map(|name| name.trim_matches('"'))
        .collect::<Vec<_>>()
        .join(" ");
    let refused = apps_sh(&Scratch::new("apps-lanes"), bash(), &["nosuch"]);
    assert!(
        stderr(&refused).contains(&format!("the apps' lanes are {listed},")),
        "{}",
        stderr(&refused)
    );
}

/// The Mac's own bash 3.2 lacks the associative arrays apps.sh reads: it
/// says so and stops before anything, never dying later with words that
/// name no cause. Shown where `/bin/bash` is older than 4, as on every Mac.
#[test]
fn an_old_bash_is_refused_with_its_reason_before_anything_starts() {
    let Ok(version) = Command::new("/bin/bash")
        .args(["-c", "echo ${BASH_VERSINFO[0]}"])
        .output()
    else {
        return;
    };
    if stdout(&version).trim().parse::<u32>().unwrap_or(0) >= 4 {
        return;
    }
    let scratch = Scratch::new("old-bash");
    let refused = apps_sh(&scratch, "/bin/bash", &["app-ios-27"]);
    assert_eq!(refused.status.code(), Some(2), "{}", stderr(&refused));
    assert!(
        stderr(&refused).contains("needs bash 4 or newer"),
        "{}",
        stderr(&refused)
    );
    assert!(
        !scratch.path().join("target").exists(),
        "something started before the refusal"
    );
}

/// A lane's app build that fails is a failure to its caller, the build's
/// own status, inside the `$(…) ||` apps.sh calls it in (the review of
/// 2026-12-02: errexit is off there, and a failed build read as built).
#[test]
fn a_failed_app_build_is_said_failed() {
    let scratch = Scratch::new("built");
    scratch.executable("src-tauri/app-for.sh", "#!/bin/sh\necho partial\nexit 3\n");
    let built = function("e2e/apps.sh", "built");
    let said = run(
        &format!(
            "root=$1 lane=$1 site=5180\n{built}\nif path=$(built ios); then echo \"built $path\"; else echo \"failed $?\"; fi"
        ),
        &[scratch.str()],
        &[],
    );
    assert!(said.status.success(), "{}", stderr(&said));
    assert_eq!(stdout(&said).trim(), "failed 3");
    assert!(
        !scratch.path().join("app-build.pid").exists(),
        "the build's pid left behind"
    );
}

/// A macOS crash report of an emulator's process `pid`, its parent
/// `parent`, the crashed thread's top frame `top`.
fn crash_report(pid: u32, parent: u32, top: &str) -> String {
    format!(
        "{{\"app_name\":\"qemu-system-aarch64\"}}\n{{\"pid\":{pid},\"parentPid\":{parent},\"threads\":[{{\"frames\":[{{\"symbol\":\"idle\"}}]}},{{\"triggered\":true,\"frames\":[{{\"symbol\":\"{top}\"}},{{\"symbol\":\"main\"}}]}}]}}\n"
    )
}

/// The lane's own emulator's crash is said with its top frame and its
/// report, by its process or its parent; another emulator's, and a report
/// older than the lane's start, are not; with no emulator, nothing.
#[test]
fn the_lanes_emulators_crash_is_said_with_its_top_frame() {
    let scratch = Scratch::new("emulator-crash");
    let reports = "home/Library/Logs/DiagnosticReports";
    let started = scratch.write("lane/started", "");
    let now = SystemTime::now();
    let set_age = |path: &Path, seconds: u64| {
        fs::File::options()
            .write(true)
            .open(path)
            .and_then(|file| file.set_modified(now - Duration::from_secs(seconds)))
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    };
    set_age(&started, 60);
    let ours = scratch.write(
        &format!("{reports}/qemu-system-aarch64-2026-11-19-120000.ips"),
        &crash_report(4242, 1, "vkQueueSubmit"),
    );
    let child = scratch.write(
        &format!("{reports}/qemu-system-aarch64-2026-11-19-120001.ips"),
        &crash_report(4300, 4242, "gfxstream_decode"),
    );
    scratch.write(
        &format!("{reports}/qemu-system-aarch64-2026-11-19-120002.ips"),
        &crash_report(999, 1, "the_other_lanes"),
    );
    let old = scratch.write(
        &format!("{reports}/qemu-system-aarch64-2026-11-19-110000.ips"),
        &crash_report(4242, 1, "an_earlier_run"),
    );
    set_age(&old, 120);
    let emulator_crash = function("e2e/apps.sh", "emulator_crash");
    let crashed = |pid: &str| {
        let said = run(
            &format!("emulator_pid=$1 lane=$2\n{emulator_crash}\nemulator_crash"),
            &[pid, scratch.path().join("lane").to_str().expect("UTF-8")],
            &[("HOME", scratch.path().join("home").to_str().expect("UTF-8"))],
        );
        assert!(said.status.success(), "{}", stderr(&said));
        let mut lines: Vec<String> = stdout(&said).lines().map(str::to_string).collect();
        lines.sort();
        lines
    };
    assert_eq!(
        crashed("4242"),
        [
            format!(
                "the emulator crashed: gfxstream_decode ({})",
                child.display()
            ),
            format!("the emulator crashed: vkQueueSubmit ({})", ours.display()),
        ]
    );
    assert!(crashed("").is_empty());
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

/// The scripts that build drop a CARGO_TARGET_DIR the caller set before
/// anything else, so a lane's builds stay in the checkout's own target/
/// (the runs' own is shared CI's).
#[test]
fn the_runs_and_lanes_drop_a_callers_target_folder() {
    for script in ["e2e/apps.sh", "src-tauri/screens.sh", "src-tauri/links.sh"] {
        let text = read(script);
        let unset = text.find("\nunset CARGO_TARGET_DIR\n");
        let first_source = text.find("\nsource ");
        assert!(
            unset.is_some() && unset < first_source,
            "{script}: no `unset CARGO_TARGET_DIR` before its first source"
        );
    }
}

/// A lane sent TERM runs its cleanup (`stop`, the EXIT trap): bash runs no
/// EXIT trap on a signal it does not trap, which left the site, the driver
/// and the tests running (the review of 2026-12-11). The lane's own two
/// trap lines, around a stand-in `stop`, while the lane waits on its tests.
#[test]
fn a_lane_sent_term_runs_its_cleanup() {
    let script = read("e2e/apps.sh");
    let traps: Vec<&str> = script
        .lines()
        .skip_while(|line| *line != "trap stop EXIT")
        .filter(|line| line.starts_with("trap "))
        .take(2)
        .collect();
    assert_eq!(
        traps,
        ["trap stop EXIT", "trap 'exit 143' INT TERM"],
        "the lane's cleanup trap and its signals' trap"
    );
    let said = run(
        &format!(
            "stop() {{ kill \"$tests\"; echo cleaned; }}\n{}\n(sleep 1; kill -TERM $$) >/dev/null 2>&1 &\nsleep 30 >/dev/null 2>&1 &\ntests=$!\nwait \"$tests\"\necho went on",
            traps.join("\n")
        ),
        &[],
        &[],
    );
    assert_eq!(said.status.code(), Some(143), "{}", stderr(&said));
    assert_eq!(stdout(&said).trim(), "cleaned");
}

/// The lines of e2e/apps.sh's `stop` that stop the step it runs.
const STOP_THE_STEP: &str = "  if [[ -n $stepping ]]; then\n    \"$ci_bin\" stop-tree \"$stepping\"\n    wait \"$stepping\" 2>/dev/null || true\n  fi\n";

/// A TERM to a lane stops the step it runs (`run_step`, shared CI's
/// `step`): its exit trap stops the step's process and the pipeline under
/// it, a lane's tests and their `tee`. A step that ends keeps its own
/// status (a sister project's, `/alignment` ci 45, 2026-12-14).
#[test]
fn a_term_stops_the_running_step() {
    let run_step = function("e2e/apps.sh", "run_step");
    let bin = ci_bin();
    let scratch = Scratch::new("step-term");
    let pids = scratch.path().join("pids");
    let pids_at = pids.to_str().expect("UTF-8");
    let script = format!(
        r#"ci_bin='{bin}'
stepping=
{run_step}
run_step false || echo "own $?" >&2
stop() {{
{STOP_THE_STEP}}}
trap stop EXIT
(sleep 1; kill -TERM $$) &
run_step bash -c 'sh -c "echo \$\$ >>$1; exec sleep 30" | sh -c "echo \$\$ >>$1; exec cat"' tests "$1""#
    );
    let started = std::time::Instant::now();
    let output = run(&script, &[pids_at], &[]);
    // Ended by the TERM, its trap run first: bash raises the signal again.
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&output.status),
        Some(15),
        "{}",
        stderr(&output)
    );
    assert!(stderr(&output).contains("own 1"), "{}", stderr(&output));
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the run waited for its step"
    );
    let started_steps = read(pids_at);
    assert_eq!(started_steps.lines().count(), 2, "{started_steps}");
    for pid in started_steps.lines() {
        let alive = Command::new("kill")
            .args(["-0", pid])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        assert!(!alive, "{pid} still runs after the TERM");
    }
}

/// An app's lane puts its long commands through `run_step` and stops it on
/// exit: its boot test and its tests (a sister project's, `/alignment` ci
/// 45).
#[test]
fn the_runners_stop_their_step_on_exit() {
    let lane = read("e2e/apps.sh");
    assert!(
        lane.contains("\nrun_step bash -c 'set -o pipefail; cargo nextest run ")
            && lane.contains(
                "\nif run_step cargo nextest run --manifest-path e2e/Cargo.toml --profile \"$browser\" \\\n  -E 'test(=boot::",
            )
            && function("e2e/apps.sh", "stop").contains(STOP_THE_STEP),
        "e2e/apps.sh: the lane's tests outside `run_step`, or `stop` not stopping it"
    );
}

/// The watcher's launchd job builds main's own xtask and runs its `watch`,
/// in the checkout the settings name (`run_repo`, xtask/src/main.rs),
/// every 2 minutes; plutil reads it.
#[test]
fn the_watchers_job_runs_mains_copy_in_the_run_checkout() {
    let plist = read("ci/watch.plist");
    let settings = read("xtask/src/main.rs");
    let repo = settings
        .lines()
        .find_map(|line| line.trim().strip_prefix("run_repo: \""))
        .and_then(|rest| rest.strip_suffix("\","))
        .expect("xtask/src/main.rs names run_repo");
    assert!(
        plist.contains(&format!("cd \"$HOME/{repo}\" &amp;&amp;")),
        "ci/watch.plist runs elsewhere than run_repo"
    );
    assert!(plist.contains(
        "--manifest-path target/ci/main/xtask/Cargo.toml --target-dir target/ci/build -- watch origin/main"
    ));
    assert!(plist.contains("<key>StartInterval</key>\n  <integer>120</integer>"));
    let lint = Command::new("plutil")
        .args(["-lint", "ci/watch.plist"])
        .output()
        .expect("plutil runs");
    assert!(lint.status.success(), "{}", stdout(&lint));
}

/// ci/shared/ is shared CI's crate at the hash xtask/pin names, file for
/// file: its Cargo.toml, README.md and src/ (ci/pin.sh brings it), and a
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
            "ci/shared/{file} differs from the pin: bring it with ci/pin.sh"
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
    let number = |key: &str| -> u16 {
        settings
            .lines()
            .find_map(|line| line.trim().strip_prefix(key))
            .and_then(|rest| rest.strip_suffix(','))
            .and_then(|port| port.parse().ok())
            .unwrap_or_else(|| panic!("xtask/src/main.rs: no `{key}…,` line"))
    };
    let (smtp, web) = settings
        .lines()
        .find_map(|line| line.trim().strip_prefix("mail: ("))
        .and_then(|rest| rest.strip_suffix("),"))
        .and_then(|pair| pair.split_once(", "))
        .and_then(|(smtp, web)| Some((smtp.parse().ok()?, web.parse().ok()?)))
        .expect("xtask/src/main.rs: the scan's `mail`");
    for port in [number("port: "), smtp, web] {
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
