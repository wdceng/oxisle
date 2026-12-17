//! The words a project's xtask takes, `cargo xtask <word> …`, each an
//! exit code: the jobs, and what the project's shell scripts call.

use std::{env, ffi::OsString, io, path::Path, time::Duration};

use anyhow::{Context, Result};

use crate::{
    Settings, check,
    git::{self, git},
    log, merge, nextest, prepare, run, scan, steps, watch,
};

const USAGE: &str = "usage: cargo xtask <word>, from the project's root:
  check                              the checks before a commit
  run <hash> <branch> [flags]        the runs at a hash
  watch <revision>                   the watcher's pass, in the run checkout
  merge <hash> <branch> <main>       a green hash merged into main
  prepare                            .sqlx/ rewritten from a copy of the development database
  scan                               the site scanned by ZAP and Nuclei in Docker
  bin                                this binary's path, for the scripts
  step [--] <command>…               a step, stopped with this process (a program: no shell function)
  in-time <seconds> [--] <command>…  a step given its seconds (124 past them)
  stop-tree <pid>                    a TERM to the process and every process under it
  line <run> <verdict> <words>…      a run's line, to the results log (1 where red)
  lane-lines <output>                a browser run's lanes judged
  nextest-counts <output>            nextest's summary: passed flaky failed
  branch-of                          the branch a line names
  mac-of                             the Mac a line names";

/// The word in `args` run with the project's settings.
pub fn run(settings: &Settings, args: &[OsString]) -> Result<u8> {
    let Some((word, rest)) = args.split_first() else {
        return usage();
    };
    match word.to_str().unwrap_or_default() {
        "run" => run::run(settings, args),
        "watch" => watch::watch(settings, args),
        "merge" => merge::merge(settings, args),
        "check" => check::check(settings, args),
        "prepare" => prepare::prepare(settings, args),
        "scan" => scan::scan(settings, args),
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
            println!("{}", log::branch_of(&git::root()?));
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

/// Every argument as text; `None` where one is not UTF-8.
fn texts(args: &[OsString]) -> Option<Vec<&str>> {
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
        Err(error) => {
            let kind = error
                .chain()
                .find_map(|cause| cause.downcast_ref::<io::Error>())
                .map(io::Error::kind);
            let code = match kind {
                Some(io::ErrorKind::NotFound) => 127,
                Some(io::ErrorKind::PermissionDenied) => 126,
                _ => return Err(error),
            };
            eprintln!("shared-ci step: {error:#}");
            Ok(code)
        }
    }
}

/// `line <run> <verdict> <words>…`: the line printed and sent to the
/// results log, its hash `CI_HASH` (else HEAD's), its branch `CI_BRANCH`
/// (else the checkout's), its Mac `CI_WHERE` (else this one); 1 where red.
fn line(settings: &Settings, rest: &[OsString]) -> Result<u8> {
    let [run, verdict, said @ ..] = rest else {
        return usage();
    };
    let (Some(run), Some(verdict)) = (run.to_str(), verdict.to_str()) else {
        return usage();
    };
    // The words as they came, a byte cut mid-letter too.
    let said: Vec<_> = said.iter().map(|word| word.to_string_lossy()).collect();
    let set = |name: &str| env::var(name).ok().filter(|value| !value.is_empty());
    let root = git::root().ok();
    let hash = match set("CI_HASH") {
        Some(hash) => hash,
        None => git(
            root.as_deref()
                .context("no CI_HASH, and not in a git repo to read HEAD")?,
            &["rev-parse", "--short=8", "HEAD"],
        )?,
    };
    let branch = match root.as_deref() {
        Some(root) => log::branch_of(root),
        None => set("CI_BRANCH").unwrap_or_else(|| "-".to_owned()),
    };
    let mac = set("CI_WHERE").unwrap_or_else(|| log::mac_of().to_owned());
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
