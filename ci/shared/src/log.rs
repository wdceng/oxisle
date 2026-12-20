//! A run's line, `<stamp> <hash> <branch> <run> <mac> <verdict>: <words>`,
//! and its way to the results log; the Mac and the branch a line names.

use std::{
    env, fmt,
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::OnceLock,
};

use anyhow::{Context, Result, bail};

use crate::{Settings, git::git, steps};

/// A verdict the crate's own lines give (a project's script may log any
/// word through `line`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Green,
    Red,
    /// A run's suite carried from an ancestor's.
    Carried,
}

impl Verdict {
    /// Green where `green`, else red.
    pub fn of(green: bool) -> Self {
        if green { Self::Green } else { Self::Red }
    }

    /// As the line writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Green => "green",
            Self::Red => "red",
            Self::Carried => "carried",
        }
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.as_str())
    }
}

/// This Mac, read once.
static MAC: OnceLock<String> = OnceLock::new();

/// The Mac a line names, its chip read from the machine ("Apple M5 Pro" is
/// M5); "-" where there is none to read.
pub fn mac_of() -> &'static str {
    MAC.get_or_init(|| {
        let brand = steps::command("sysctl")
            .args(["-n", "machdep.cpu.brand_string"])
            .stderr(Stdio::null())
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default();
        chip_of(&brand).unwrap_or("-").to_owned()
    })
}

/// The first `M` and its digits in a chip's brand.
fn chip_of(brand: &str) -> Option<&str> {
    brand.match_indices('M').find_map(|(at, _)| {
        let digits = brand[at + 1..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count();
        (digits > 0).then(|| &brand[at..=at + digits])
    })
}

/// A Mac's ssh alias: its chip in lower case.
pub fn alias_of(mac: &str) -> String {
    mac.to_lowercase()
}

/// The home folder: the results log, the run checkout and the templates
/// beside it.
pub fn home() -> Result<PathBuf> {
    env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .context("HOME not set")
}

/// The branch a line names: `CI_BRANCH`, else the checkout's own where
/// there is a repo, else "-" (a detached hash, or no repo).
pub fn branch_of(root: Option<&Path>) -> String {
    env::var("CI_BRANCH")
        .ok()
        .filter(|branch| !branch.is_empty())
        .or_else(|| git(root?, &["branch", "--show-current"]).ok())
        .filter(|branch| !branch.is_empty())
        .unwrap_or_else(|| "-".to_owned())
}

/// The date and time a line opens with, by `date` as the shell's lines.
pub fn stamp() -> Result<String> {
    date("+%Y-%m-%d %H:%M")
}

/// Today, as the daily audit's day: `2026-12-17`.
pub fn today() -> Result<String> {
    date("+%Y-%m-%d")
}

/// `date` in `format`.
pub(crate) fn date(format: &str) -> Result<String> {
    let out = steps::command("date")
        .arg(format)
        .output()
        .context("date did not run")?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// A run's line, `<stamp> <hash> <branch> <run> <mac> <verdict>: <words>`,
/// printed and sent to the results log: its text.
pub fn line(
    settings: &Settings,
    hash: &str,
    branch: &str,
    run: &str,
    mac: &str,
    verdict: &str,
    words: &str,
) -> Result<String> {
    let text = format!(
        "{} {hash} {branch} {run} {mac} {verdict}: {words}",
        stamp()?
    );
    say(settings, &text);
    Ok(text)
}

/// A line's text, printed and sent to the results log.
fn say(settings: &Settings, text: &str) {
    println!("{text}");
    if let Err(error) = to_log(settings, text) {
        eprintln!("the results log not reached: its lines are in this output ({error:#})");
    }
}

/// The line appended to the results log: here on the Mac that keeps it,
/// over ssh from any other, never into a log of this Mac's own.
fn to_log(settings: &Settings, text: &str) -> Result<()> {
    let log = env::var("E2E_RESULTS_LOG")
        .ok()
        .filter(|log| !log.is_empty())
        .unwrap_or_else(|| settings.log.to_owned());
    // Under the home folder on both sides, as the shell's `~/"$log"`.
    let log = log.trim_start_matches('/');
    let line = format!("{text}\n");
    if mac_of() == settings.log_mac {
        let path = home()?.join(log);
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .with_context(|| format!("{} not opened", path.display()))?;
        // One write a line, so two runs' lines never interleave.
        file.write_all(line.as_bytes())
            .with_context(|| format!("{} not written", path.display()))
    } else {
        let mut ssh = steps::command("ssh")
            .arg(alias_of(settings.log_mac))
            .arg(format!("cat >> ~/{}", quoted(log)))
            .stdin(Stdio::piped())
            .spawn()
            .context("ssh did not start")?;
        let mut stdin = ssh.stdin.take().context("ssh took no input")?;
        stdin
            .write_all(line.as_bytes())
            .context("ssh took no input")?;
        drop(stdin);
        let status = ssh.wait().context("ssh not waited for")?;
        if !status.success() {
            bail!("ssh {} exited {status}", alias_of(settings.log_mac));
        }
        Ok(())
    }
}

/// A word as the other side's shell reads it alone: as it is where it is
/// plain, else in single quotes.
pub fn quoted(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_./-+:@%,".contains(&byte));
    if plain {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chip_is_its_m_and_digits() {
        assert_eq!(chip_of("Apple M5 Pro"), Some("M5"));
        assert_eq!(chip_of("Apple M12 Max"), Some("M12"));
        assert_eq!(chip_of("Intel(R) Core(TM) i7"), None);
        assert_eq!(chip_of("Mac M"), None);
    }

    #[test]
    fn a_path_is_quoted_for_the_other_shell_where_it_needs_it() {
        assert_eq!(
            quoted("Developer/demo-ci-results.log"),
            "Developer/demo-ci-results.log"
        );
        assert_eq!(quoted("a log's name"), r"'a log'\''s name'");
        assert_eq!(quoted("$HOME"), "'$HOME'");
    }
}
