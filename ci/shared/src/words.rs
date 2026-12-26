//! The words a project's xtask takes, `cargo xtask <word> …`, each an
//! exit code: the jobs, and what the project's shell scripts call.

use std::{env, ffi::OsString, path::Path, time::Duration};

use anyhow::{Context, Result};

use crate::{
    Settings, app_for, bundle, categories, check, dev, dist, git, green, icons, lanes, log, merge,
    nextest, opaque, placeholder, prepare, probe, push, queue, release, rows, run, running, scan,
    screens, sign_in, site, split, steps, wait, watch, watcher,
};

const USAGE: &str = "usage: cargo xtask <word>, from the project's root:
  check                              the checks before a commit
  dev [--lan]                        the watch loop, this project's old one stopped first; --lan: on every address
  run <hash> <branch> [flags]        the runs at a hash
  watch <revision>                   the watcher's pass, in the run checkout
  watcher install|remove             the watcher's launchd job on the run Mac, from shared CI's plist
  merge <hash> <branch> <main>       a green hash merged into main
  queue                              main's verdict, then every branch it does not hold: waiting, testing, green, red
  queue --merge                      each green one that merges clean merged, one after another, then the list
  queue --take-main                  main merged into the branch checked out here, the task list row by row
  rows-merge <base> <main> <branch> <into>  the task list merged row by row, as merge's git calls it
  wait <hash>                        a hash's run waited for: its verdict and lines (0 green)
  green [<rev>]                      before a deploy: its verdict (0 green), else the checks
  wasm-size                          the release front end built: each file's size, raw and gzip
  split-names                        the split front end built twice: the same names, the loader there
  dist <deploy>                      a deploy's build: its gates, then dist/ (the binary, hash.txt, site/)
  release-try                        the release built and served beside the watch loop, until Ctrl-C
  push <branch> --lane <filter|none> a task's branch pushed with its tip's lane note
  prepare                            .sqlx/ rewritten from a copy of the development database
  scan                               the site scanned by ZAP and Nuclei in Docker
  scan-site                          the scan's site, built, seeded, served until a TERM
  sign-in                            the scan's admin signed in on the scan's site: its cookie
  site-build                         the site and the tests, refused beside a lane or the scan
  site-seed <lane>                   a fresh database in the lane's folder, seeded
  site-serve <lane> <smtp> <web>     Mailpit and the server, until a TERM
  site-up <lane> <site> [<driver>]   the site and the driver up within a minute
  ports-free <port>…                 each port free, or exit 1
  probe statuses|headers|burst|redirects|sigterm …  a running site's hand checks, a line each (1 where one misses)
  lane-hold <name> <pid>             a lane's name held while its process lives
  lane-turn <name> <pid>             the same, its turn waited for (one app build at a time)
  lanes-running                      the lanes and the scan running here
  lanes-running --mac                every repo's lanes and scans on this Mac, with their pids
  lane-ports <lane>                  its ports: site smtp web driver wda
  lane-device <lane>                 its device: simulator <name>, emulator <avd> <port>, or none
  lane-beside <lane>                 0 where it may start beside the lanes running here
  lane-driver <lane>                 its driver's words (tab-separated), then its binary
  lane <lane> [nextest's args]       the lane run: site, device, driver, boot test, tests;
                                     a bar's name (E2E_LANES, E2E_MAC) runs its lanes
  lane <lane> --on <host> --at <rev> [args]  the same on that Mac at the commit, its lines written here
  full m1|m5 [--at <hash>]           the Mac's rounds of the full run, to the results log; --at: started on that Mac at the hash
  lane-boot <lane> [<built>]         its device booted (an app lane's app started over), its id and driver said, held until a TERM
  lane-stop <lane> <id>              a device a lane left, shut down
  emulator-crashes <folder> <pid>    macOS's crash reports of that emulator since the lane's seed
  lane-summary <lane> [<folder>]     its summary from its folder's files, as a bar says it
  app-for config <apple|android> <a> the Tauri app's config merged for a run's site, its path
  app-for android|ios <address>      the app built for a run's site (E2E_APP_RELEASE=1: release), its path
  bundle android [--symbols]         the Play bundle built, then checked: signed, stripped (--symbols: each .dbg there)
  screens [--turn] [--http(s)://<a>] the app's pictures on this Mac's devices, the Mac's own last
  screens … --on <host>              the pictures of HEAD's hash on that Mac, copied back as taken
  screens --stop [--on <host>]       this repo's pictures run stopped, here or there
  categories <libapp.a> <binary>     every category method of the library linked in the iPhone app
  opaque <png>…                      each iOS icon drawn onto white, its alpha channel gone
  placeholder <webp>…                each picture's 32px WebP placeholder: width, height, base64
  icons [<kind>…]                    the app's icons from icons/source: desktop, mac, phones, android
  fetch-chromedriver <major> <dir>   chromedriver for Chrome's major, into the folder
  setup                              the toolchain checked; the floor and beta browsers fetched where missing, the beta apps and devices checked
  bin                                this binary's path, for the scripts
  step [--] <command>…               a step, stopped with this process (a program: no shell function)
  in-time <seconds> [--] <command>…  a step given its seconds (124 past them)
  stop-tree <pid>                    a TERM to the process and every process under it
  line <run> <verdict> <words>…      a run's line, to the results log (1 where red)
  line --at <rev> --branch <b> --where <device> <run> …  the same, its hash, branch and Mac given
  lane-lines <output>                a browser run's lanes judged
  nextest-counts <output>            nextest's summary: passed flaky failed
  branch-of                          the branch a line names
  mac-of                             the Mac a line names";

/// The word in `args` run with the project's settings.
pub fn run(settings: &Settings, args: &[OsString]) -> Result<u8> {
    let Some((word, rest)) = args.split_first() else {
        return usage();
    };
    if let Some(code) = site::word(settings, args).or_else(|| lanes::word(settings, args)) {
        return Ok(code);
    }
    match word.to_str().unwrap_or_default() {
        "lane-hold" | "lane-turn" => Ok(running::hold_word(args)),
        "lanes-running" => Ok(running::running_word(args)),
        "app-for" => Ok(app_for::word(settings, rest)),
        "screens" => Ok(screens::word(settings, rest)),
        "categories" => Ok(categories::word(rest)),
        "opaque" => Ok(opaque::word(rest)),
        "placeholder" => Ok(placeholder::word(rest)),
        "dev" => Ok(dev::word(settings, rest)),
        "split-names" => Ok(split::word(settings, rest)),
        "bundle" => Ok(bundle::word(settings, rest)),
        "probe" => Ok(probe::word(settings, rest)),
        "icons" => icons::icons(settings, args),
        "run" => run::run(settings, args),
        "watch" => watch::watch(settings, args),
        "watcher" => watcher::watcher(settings, args),
        "merge" => merge::merge(settings, args),
        "queue" => queue::queue(settings, args),
        "rows-merge" => rows::word(rest),
        "wait" => wait::wait(settings, args),
        "green" => green::green(settings, args),
        "wasm-size" => release::wasm_size(settings, args),
        "dist" => dist::dist(settings, args),
        "release-try" => release::release_try(settings, args),
        "push" => push::push(settings, args),
        "check" => check::check(settings, args),
        "prepare" => prepare::prepare(settings, args),
        "scan" => scan::scan(settings, args),
        "sign-in" => Ok(sign_in::word(settings, args)),
        "bin" => match rest {
            [] => {
                let binary = env::current_exe().context("this binary's path not read")?;
                println!("{}", binary.display());
                Ok(0)
            }
            _ => usage(),
        },
        "step" => match command_of(rest) {
            Some(command) => step(command, None),
            None => usage(),
        },
        "in-time" => match rest.split_first() {
            Some((seconds, command)) => {
                let Some(seconds) = seconds.to_str().and_then(|text| text.parse::<u64>().ok())
                else {
                    return usage();
                };
                match command_of(command) {
                    Some(command) => step(command, Some(Duration::from_secs(seconds))),
                    None => usage(),
                }
            }
            None => usage(),
        },
        "stop-tree" => match texts(rest).as_deref() {
            // 0 and 1 hold every process: never a tree to stop.
            Some([process]) => match process.parse::<u32>() {
                Ok(process) if process > 1 => {
                    steps::stop_tree(process);
                    Ok(0)
                }
                _ => usage(),
            },
            _ => usage(),
        },
        "line" => line(settings, rest),
        "lane-lines" => match texts(rest).as_deref() {
            Some([output]) => {
                let text = read_output(output)?;
                for lane in nextest::lane_lines(&text, Path::new(".")) {
                    println!("{lane}");
                }
                Ok(0)
            }
            _ => usage(),
        },
        "nextest-counts" => match texts(rest).as_deref() {
            // A missing output is no summary, as the shell's `grep -s`.
            Some([output]) => {
                if let Some(counts) = nextest::counts(&nextest::read(Path::new(output))) {
                    println!("{} {} {}", counts.passed, counts.flaky, counts.failed);
                }
                Ok(0)
            }
            _ => usage(),
        },
        "branch-of" if rest.is_empty() => {
            println!("{}", log::branch_of(git::root().ok().as_deref()));
            Ok(0)
        }
        "mac-of" if rest.is_empty() => {
            println!("{}", log::mac_of());
            Ok(0)
        }
        _ => usage(),
    }
}

/// The usage, refused.
fn usage() -> Result<u8> {
    eprintln!("{USAGE}");
    Ok(2)
}

/// A word whose setting the project does not have: what is missing and its
/// `field` said, the exit 2 of a wrong call.
pub(crate) fn missing(word: &str, what: &str, field: &str) -> u8 {
    eprintln!("shared-ci {word}: no {what} in this project's settings ({field})");
    2
}

/// How a word's work ended: its own exit, 130 stopped, else its words said
/// and 1.
pub(crate) fn ended(word: &str, work: Result<u8, String>) -> u8 {
    match work {
        Ok(code) => code,
        Err(said) if said == steps::STOPPED || steps::stopped() => 130,
        Err(said) => {
            if !said.is_empty() {
                eprintln!("shared-ci {word}: {said}");
            }
            1
        }
    }
}

/// Every argument as text; `None` where one is not UTF-8.
pub(crate) fn texts(args: &[OsString]) -> Option<Vec<&str>> {
    args.iter().map(|arg| arg.to_str()).collect()
}

/// A command's words, after a `--` where there is one; `None` where empty.
fn command_of(args: &[OsString]) -> Option<&[OsString]> {
    let command = match args.split_first() {
        Some((first, rest)) if first == "--" => rest,
        _ => args,
    };
    (!command.is_empty()).then_some(command)
}

/// A file of a run's output, read whole.
fn read_output(path: &str) -> Result<String> {
    let path = Path::new(path);
    if !path.is_file() {
        anyhow::bail!("{}: no such output", path.display());
    }
    Ok(nextest::read(path))
}

/// `step` and `in-time`: the command's own exit code, 130 stopped, 124
/// out of time; as bash, 127 for a command not found, 126 for one that
/// cannot run.
fn step(command: &[OsString], limit: Option<Duration>) -> Result<u8> {
    let (program, args) = command.split_first().context("no command")?;
    match steps::run(steps::command(program).args(args), limit) {
        Ok(outcome) => Ok(outcome.code()),
        Err(error) => match steps::not_started(&error) {
            Some(code) => {
                eprintln!("shared-ci step: {error:#}");
                Ok(code)
            }
            None => Err(error),
        },
    }
}

/// The flags before a line's run: `--at <rev>`, `--branch <b>`, `--where
/// <device>`, each once (a `-` alone is a value: no branch); the rest after
/// them, or none where one is wrong.
fn line_flags(rest: &[OsString]) -> Option<([Option<String>; 3], &[OsString])> {
    let mut flags: [Option<String>; 3] = [None, None, None];
    let mut rest = rest;
    while let [flag, value, after @ ..] = rest {
        let at = match flag.to_str() {
            Some("--at") => 0,
            Some("--branch") => 1,
            Some("--where") => 2,
            _ => break,
        };
        let value = value
            .to_str()
            .filter(|value| !value.is_empty() && (*value == "-" || !value.starts_with('-')))?;
        if flags[at].replace(value.to_owned()).is_some() {
            return None;
        }
        rest = after;
    }
    Some((flags, rest))
}

/// `line [--at <rev>] [--branch <b>] [--where <device>] <run> <verdict>
/// <words>…`: the line printed and sent to the results log, its hash the
/// revision's short hash, else `CI_HASH`, else HEAD's; its branch the one
/// given, else `CI_BRANCH`, else the checkout's; its Mac the device
/// given, else `CI_WHERE`, else this one; 1 where red.
fn line(settings: &Settings, rest: &[OsString]) -> Result<u8> {
    let Some(([at, branch, place], rest)) = line_flags(rest) else {
        return usage();
    };
    let [run, verdict, said @ ..] = rest else {
        return usage();
    };
    // A verdict green, red or a full run's done alone: a flag's missing
    // value never shifts a run's words into a line that is not red.
    let (Some(run), Some(verdict @ ("green" | "red" | "done"))) = (run.to_str(), verdict.to_str())
    else {
        return usage();
    };
    // The words as they came, a byte cut mid-letter too.
    let said: Vec<_> = said.iter().map(|word| word.to_string_lossy()).collect();
    let set = |name: &str| env::var(name).ok().filter(|value| !value.is_empty());
    let root = git::root().ok();
    let hash = match (at, set("CI_HASH")) {
        (Some(at), _) => git::short(
            root.as_deref()
                .with_context(|| format!("not in a git repo to read {at}"))?,
            &at,
        )?,
        (None, Some(hash)) => hash,
        (None, None) => git::short(
            root.as_deref()
                .context("no CI_HASH, and not in a git repo to read HEAD")?,
            "HEAD",
        )?,
    };
    let branch = branch.unwrap_or_else(|| log::branch_of(root.as_deref()));
    let mac = place
        .or_else(|| set("CI_WHERE"))
        .unwrap_or_else(|| log::mac_of().to_owned());
    log::line(
        settings,
        &hash,
        &branch,
        run,
        &mac,
        verdict,
        &said.join(" "),
    )?;
    Ok(u8::from(verdict == "red"))
}
