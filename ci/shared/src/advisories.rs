//! The advisories at a hash: cargo audit over each lock the settings name
//! (the accepted ones left out by `.cargo/audit.toml`), then, where the
//! project has npm packages, npm's held against the accepted list in
//! `.claude/deps.md`, since npm has no ignore file, then Gradle's own for
//! each tracked wrapper (`gradle.rs`). Each runs whatever the one before
//! found. The verdict is green while only accepted ones remain;
//! red names the ids no one accepted, each cargo id with its crate and
//! lock; an accepted id npm no longer reports is named too. One cargo audit
//! at a time on the Mac, every project's: cargo audit locks its database
//! while it fetches, not while it reads it after.

use std::{
    env,
    fs::{self, File},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::{
    Settings, gradle,
    lock::Lock,
    log,
    steps::{self, Outcome},
};

/// The lock every cargo audit on the Mac takes, beside its database:
/// `CARGO_HOME`, else `~/.cargo`, as cargo audit finds it.
fn audit_lock() -> Result<PathBuf> {
    let home = match env::var_os("CARGO_HOME").filter(|home| !home.is_empty()) {
        Some(home) => PathBuf::from(home),
        None => log::home()?.join(".cargo"),
    };
    fs::create_dir_all(&home).with_context(|| format!("{} not made", home.display()))?;
    Ok(home.join("advisory-db.shared-ci.lock"))
}

/// The list whose "Accepted advisories" section holds the npm ids the
/// project accepts under `### npm`, from the project's root.
const DEPS: &str = ".claude/deps.md";

/// The warnings a run allows: a crate no one keeps up or a release pulled.
/// Any other kind (unsound, notice) is red as a vulnerability is, unless
/// `.cargo/audit.toml` ignores its id.
const ALLOWED: [&str; 2] = ["unmaintained", "yanked"];

/// Ids and their crate or package, in the order first found, each once.
type Found = Vec<(String, String)>;

/// `id` set to `name`, in its first place where it is there already.
fn set(found: &mut Found, id: String, name: String) {
    match found.iter_mut().find(|(at, _)| *at == id) {
        Some((_, was)) => *was = name,
        None => found.push((id, name)),
    }
}

/// A JSON value's text, empty where it is none.
pub(crate) fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The vulnerabilities `cargo audit --json` reports, its RustSec id to its
/// crate, with the warnings of a kind not allowed among them, and the
/// allowed warnings (unmaintained, yanked) as words.
fn crates(json: &str) -> Result<(Found, Vec<String>)> {
    let report: Value = serde_json::from_str(json)?;
    let Some(list) = report["vulnerabilities"]["list"].as_array() else {
        bail!("no vulnerabilities in its answer");
    };
    let mut found = Found::new();
    for vulnerability in list {
        set(
            &mut found,
            text(&vulnerability["advisory"]["id"]),
            text(&vulnerability["package"]["name"]),
        );
    }
    let mut warned = Vec::new();
    if let Some(warnings) = report["warnings"].as_object() {
        for (kind, list) in warnings {
            for warning in list.as_array().into_iter().flatten() {
                let name = text(&warning["package"]["name"]);
                let id = warning["advisory"]["id"].as_str();
                if !ALLOWED.contains(&kind.as_str()) {
                    let id = id.map_or_else(|| format!("{kind} {name}"), str::to_owned);
                    set(&mut found, id, name);
                    continue;
                }
                let version = text(&warning["package"]["version"]);
                let id = id.map(|id| format!(" ({id})")).unwrap_or_default();
                warned.push(format!("{kind} {name} {version}{id}"));
            }
        }
    }
    Ok((found, warned))
}

/// Each advisory `npm audit --json` reports, its GHSA id (or, without one,
/// its address or npm's number) to its package.
fn reported(json: &str) -> Result<Found> {
    let report: Value = serde_json::from_str(json)?;
    if !report["error"].is_null() || report["vulnerabilities"].is_null() {
        match report["error"]["summary"].as_str() {
            Some(summary) => bail!("{summary}"),
            None => bail!("no vulnerabilities in its answer"),
        }
    }
    let mut found = Found::new();
    for vulnerability in report["vulnerabilities"]
        .as_object()
        .into_iter()
        .flat_map(|all| all.values())
    {
        for via in vulnerability["via"].as_array().into_iter().flatten() {
            if !via.is_object() {
                continue;
            }
            let url = text(&via["url"]);
            let id = match ghsa_ids(&url).first() {
                Some(id) => (*id).to_owned(),
                None if !via["url"].is_null() => url,
                None => format!("npm {}", text(&via["source"])),
            };
            set(&mut found, id, text(&via["name"]));
        }
    }
    Ok(found)
}

/// The GHSA ids in a text (`GHSA-xxxx-xxxx-xxxx`), in order.
fn ghsa_ids(text: &str) -> Vec<&str> {
    let group = |part: &str| {
        part.len() == 4
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    };
    text.match_indices("GHSA-")
        .filter_map(|(at, _)| {
            let id = text.get(at..at + 19)?;
            let mut parts = id.split('-').skip(1);
            (parts.by_ref().take(3).filter(|part| group(part)).count() == 3).then_some(id)
        })
        .collect()
}

/// What the list accepts of one kind: the GHSA ids its part names, and the
/// part's text, which can name another id as the red line prints it (an
/// address, `npm 8`, `CVE-2026-0099`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Accepted {
    ids: Vec<String>,
    part: String,
}

impl Accepted {
    /// Whether the part names `id`, whole.
    fn holds(&self, id: &str) -> bool {
        let ends = |c: Option<char>| !c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-');
        !id.is_empty()
            && self.part.match_indices(id).any(|(at, _)| {
                ends(self.part[..at].chars().next_back())
                    && ends(self.part[at + id.len()..].chars().next())
            })
    }
}

/// What the list's "Accepted advisories" accept in its `### npm` part
/// alone: another kind's (Cargo, Gradle) are never npm's to report.
fn accepted(markdown: &str) -> Result<Accepted> {
    let section =
        accepted_section(markdown).with_context(|| format!("no Accepted advisories in {DEPS}"))?;
    accepted_under(&section, "npm")
        .with_context(|| format!("no ### npm under Accepted advisories in {DEPS}"))
}

/// The list's "Accepted advisories" section.
fn accepted_section(markdown: &str) -> Option<String> {
    heading_part(markdown, "## ", |title| {
        title.starts_with("Accepted advisories")
    })
}

/// What the section's `### <kind>` part accepts, each GHSA id once.
fn accepted_under(section: &str, kind: &str) -> Option<Accepted> {
    let part = heading_part(section, "### ", |title| {
        title
            .strip_prefix(kind)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
    })?;
    let mut ids: Vec<String> = Vec::new();
    for id in ghsa_ids(&part) {
        if !ids.iter().any(|known| known == id) {
            ids.push(id.to_owned());
        }
    }
    Some(Accepted { ids, part })
}

/// What is accepted under `### Gradle`; nothing without the list or the
/// part, since most projects accept none. An id there OSV does not report
/// is not named as ended: the part holds the build's libraries' too.
fn gradle_accepted(root: &Path) -> Accepted {
    fs::read_to_string(root.join(DEPS))
        .ok()
        .and_then(|markdown| accepted_under(&accepted_section(&markdown)?, "Gradle"))
        .unwrap_or_default()
}

/// Each tracked wrapper's Gradle asked of OSV, a version once: the lines
/// kept and what is red; `None` where a TERM stopped it.
fn gradle_audit(root: &Path, dir: &Path) -> Result<Option<(Vec<String>, Vec<String>)>> {
    let mut said = Vec::new();
    let mut red = Vec::new();
    let known = gradle_accepted(root);
    let mut asked: Vec<(String, Vec<String>)> = Vec::new();
    for (at, wrapper) in gradle::wrappers(root)?.iter().enumerate() {
        let version = match gradle::version(root, wrapper) {
            Ok(version) => version,
            Err(error) => {
                said.extend(unanswered(wrapper, &format!("{error:#}"), b"", ""));
                red.push(format!("{wrapper} no answer"));
                continue;
            }
        };
        let before = asked.iter().find(|(of, _)| *of == version);
        let ids = if let Some((_, ids)) = before {
            ids.clone()
        } else {
            let question = gradle::question(&version);
            let args = [
                "-sSf",
                "--max-time",
                "60",
                "--retry",
                "2",
                "-d",
                &question,
                gradle::OSV,
            ];
            let Some((stdout, stderr)) = answer(root, dir, &format!("gradle-{at}"), "curl", &args)?
            else {
                return Ok(None);
            };
            match std::str::from_utf8(&stdout)
                .map_err(anyhow::Error::from)
                .and_then(gradle::found)
            {
                Ok(ids) => {
                    asked.push((version.clone(), ids.clone()));
                    ids
                }
                Err(error) => {
                    said.extend(unanswered(wrapper, &error.to_string(), &stdout, &stderr));
                    red.push(format!("{wrapper} no answer"));
                    continue;
                }
            }
        };
        let (kept, fresh): (Vec<String>, Vec<String>) =
            ids.into_iter().partition(|id| known.holds(id));
        let listed = |ids: &[String]| {
            if ids.is_empty() {
                "none".to_owned()
            } else {
                ids.join(", ")
            }
        };
        said.push(format!(
            "{wrapper}: Gradle {version}: {}; accepted {}",
            listed(&fresh),
            listed(&kept)
        ));
        red.extend(
            fresh
                .iter()
                .map(|id| format!("{id} (Gradle {version}) in {wrapper}")),
        );
    }
    Ok(Some((said, red)))
}

/// The text from the first line `<mark><title>` whose title is the one,
/// to the next line opening with `mark`.
fn heading_part(text: &str, mark: &str, wanted: impl Fn(&str) -> bool) -> Option<String> {
    let mut part: Option<String> = None;
    for line in text.lines() {
        if let Some(title) = line.strip_prefix(mark) {
            if part.is_some() {
                break;
            }
            if wanted(title) {
                part = Some(String::new());
            }
            continue;
        }
        if let Some(part) = part.as_mut() {
            part.push_str(line);
            part.push('\n');
        }
    }
    part
}

/// The reported ones not accepted, the accepted ones still reported, and
/// the accepted ones npm no longer reports.
#[derive(Debug, PartialEq, Eq)]
struct Verdict {
    fresh: Found,
    kept: Found,
    gone: Vec<String>,
}

fn verdict(found: &Found, known: &Accepted) -> Verdict {
    let (kept, fresh) = found.iter().cloned().partition(|(id, _)| known.holds(id));
    Verdict {
        fresh,
        kept,
        gone: known
            .ids
            .iter()
            .filter(|id| !found.iter().any(|(at, _)| at == *id))
            .cloned()
            .collect(),
    }
}

/// Each id with its crate or package, and the lock it was found in.
fn named(pairs: &Found, lock: Option<&str>) -> Vec<String> {
    pairs
        .iter()
        .map(|(id, name)| match lock {
            Some(lock) => format!("{id} ({name}) in {lock}"),
            None => format!("{id} ({name})"),
        })
        .collect()
}

/// What a command that gave no report said: why, the first 300 bytes of
/// its answer and its errors, each line kept in the output.
fn unanswered(what: &str, why: &str, stdout: &[u8], stderr: &str) -> Vec<String> {
    let mut lines = vec![format!("{what}: no answer: {why}")];
    let began = String::from_utf8_lossy(&stdout[..stdout.len().min(300)]);
    if !began.trim().is_empty() {
        let quoted = serde_json::to_string(&began).unwrap_or_default();
        lines.push(format!("  its answer began: {quoted}"));
    }
    lines.extend(
        stderr
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| format!("  {line}")),
    );
    lines
}

/// The advisories' answer: green or red, and the words its line says.
#[derive(Debug)]
struct Answer {
    green: bool,
    words: String,
}

/// The advisories of the tree in `root`, its lines kept in `out`; `None`
/// where a TERM stopped it.
fn audit(root: &Path, settings: &Settings, out: &Path) -> Result<Option<Answer>> {
    let dir = out.parent().context("the output's folder")?;
    let mut said: Vec<String> = Vec::new();
    let mut red: Vec<String> = Vec::new();
    let mut gone: Vec<String> = Vec::new();
    if settings.locks.is_empty() {
        said.push("cargo: no answer: no lock named (the settings' locks)".to_owned());
        red.push("no lock named".to_owned());
    }
    for (at, lock) in settings.locks.iter().enumerate() {
        let Some(_audit_held) = Lock::wait(&audit_lock()?)? else {
            return Ok(None);
        };
        let Some((stdout, stderr)) = answer(
            root,
            dir,
            &format!("audit-{at}"),
            "cargo",
            &["audit", "--json", "--file", lock],
        )?
        else {
            return Ok(None);
        };
        match std::str::from_utf8(&stdout)
            .map_err(anyhow::Error::from)
            .and_then(crates)
        {
            Ok((found, warned)) => {
                let ids = named(&found, Some(lock));
                let listed = if ids.is_empty() {
                    "no vulnerability".to_owned()
                } else {
                    ids.join(", ")
                };
                said.push(format!("{lock}: {listed}"));
                said.extend(warned.iter().map(|warning| format!("  allowed: {warning}")));
                red.extend(ids);
            }
            Err(error) => {
                said.extend(unanswered(lock, &error.to_string(), &stdout, &stderr));
                red.push(format!("{lock} no answer"));
            }
        }
    }
    if settings.npm {
        let known = fs::read_to_string(root.join(DEPS))
            .with_context(|| format!("{DEPS} not read"))
            .and_then(|markdown| accepted(&markdown));
        match known {
            Err(error) => {
                said.extend(unanswered("npm", &format!("{error:#}"), b"", ""));
                red.push("npm no answer".to_owned());
            }
            Ok(known) => {
                let Some((stdout, stderr)) =
                    answer(root, dir, "npm-audit", "npm", &["audit", "--json"])?
                else {
                    return Ok(None);
                };
                match std::str::from_utf8(&stdout)
                    .map_err(anyhow::Error::from)
                    .and_then(reported)
                {
                    Ok(found) => {
                        let found = verdict(&found, &known);
                        let kept = named(&found.kept, None);
                        let kept = if kept.is_empty() {
                            "none".to_owned()
                        } else {
                            kept.join(", ")
                        };
                        said.push(format!("npm: accepted {kept}"));
                        gone = found.gone;
                        red.extend(named(&found.fresh, None));
                    }
                    Err(error) => {
                        said.extend(unanswered("npm", &error.to_string(), &stdout, &stderr));
                        red.push("npm no answer".to_owned());
                    }
                }
            }
        }
    }
    match gradle_audit(root, dir) {
        Ok(None) => return Ok(None),
        Ok(Some((lines, found))) => {
            said.extend(lines);
            red.extend(found);
        }
        Err(error) => {
            said.extend(unanswered("Gradle", &format!("{error:#}"), b"", ""));
            red.push("Gradle no answer".to_owned());
        }
    }
    let ended = if gone.is_empty() {
        String::new()
    } else {
        format!("; no longer reported, out of {DEPS}: {}", gone.join(", "))
    };
    let answer = if red.is_empty() {
        Answer {
            green: true,
            words: format!("accepted alone{ended}"),
        }
    } else {
        Answer {
            green: false,
            words: format!("{}{ended} ({})", red.join(", "), out.display()),
        }
    };
    said.push(format!(
        "{}: {}",
        log::Verdict::of(answer.green),
        answer.words
    ));
    fs::write(out, said.join("\n") + "\n")
        .with_context(|| format!("{} not written", out.display()))?;
    Ok(Some(answer))
}

/// The advisories of the tree in `root` as their line says them: its
/// verdict and words; `None` where a TERM stopped them.
pub fn judged(root: &Path, settings: &Settings, out: &Path) -> Option<(log::Verdict, String)> {
    match audit(root, settings, out) {
        Ok(Some(answer)) => Some((log::Verdict::of(answer.green), answer.words)),
        Ok(None) => None,
        Err(error) => Some((
            log::Verdict::Red,
            format!("no answer: {error:#} ({})", out.display()),
        )),
    }
}

/// A command's answer in `root`, a step, its output and errors kept beside
/// the advisories' (`<name>.json`, `<name>.err`); `None` where stopped. A
/// command that did not start is an empty answer and its error.
fn answer(
    root: &Path,
    dir: &Path,
    name: &str,
    program: &str,
    args: &[&str],
) -> Result<Option<(Vec<u8>, String)>> {
    let json = dir.join(format!("{name}.json"));
    let err = dir.join(format!("{name}.err"));
    let files = File::create(&json).and_then(|out| Ok((out, File::create(&err)?)));
    let (out, errors) = files.with_context(|| format!("{} not made", json.display()))?;
    let ran = steps::run(
        steps::command(program)
            .args(args)
            .current_dir(root)
            .env_remove("CARGO_TARGET_DIR")
            .stdout(out)
            .stderr(errors),
        None,
    );
    match ran {
        Ok(Outcome::Stopped) => return Ok(None),
        Ok(_) => {}
        Err(error) => return Ok(Some((Vec::new(), format!("{error:#}")))),
    }
    let stdout = fs::read(&json).unwrap_or_default();
    let stderr = String::from_utf8_lossy(&fs::read(&err).unwrap_or_default()).into_owned();
    Ok(Some((stdout, stderr)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pairs(list: &[(&str, &str)]) -> Found {
        list.iter()
            .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
            .collect()
    }

    #[test]
    fn cargo_audits_vulnerabilities_are_read_by_id_its_warnings_as_words() {
        let answer = json!({
            "vulnerabilities": {"found": true, "count": 1, "list": [
                {"advisory": {"id": "RUSTSEC-2026-0001"}, "package": {"name": "a-crate", "version": "1.0.0"}}
            ]},
            "warnings": {
                "unmaintained": [{"advisory": {"id": "RUSTSEC-2026-0002"}, "package": {"name": "old", "version": "0.4.0"}}],
                "yanked": [{"advisory": null, "package": {"name": "gone", "version": "0.2.17"}}],
                "unsound": [{"advisory": {"id": "RUSTSEC-2026-0003"}, "package": {"name": "unsafe-one", "version": "0.18.0"}}]
            }
        });
        let (found, warned) = crates(&answer.to_string()).expect("read");
        assert_eq!(
            found,
            pairs(&[
                ("RUSTSEC-2026-0001", "a-crate"),
                ("RUSTSEC-2026-0003", "unsafe-one")
            ]),
            "an unsound crate is red as a vulnerability"
        );
        assert_eq!(
            warned,
            [
                "unmaintained old 0.4.0 (RUSTSEC-2026-0002)",
                "yanked gone 0.2.17"
            ]
        );
        let refused = crates("{}").expect_err("no list");
        assert!(refused.to_string().contains("no vulnerabilities"));
    }

    fn npm(vulnerabilities: Value) -> String {
        json!({"auditReportVersion": 2, "vulnerabilities": vulnerabilities, "metadata": {}})
            .to_string()
    }

    fn cross_spawn() -> Value {
        json!({"name": "cross-spawn", "via": [
            {"source": 1, "name": "cross-spawn", "url": "https://github.com/advisories/GHSA-ghv9-86vm-4v8m"},
            {"source": 2, "name": "cross-spawn", "url": "https://github.com/advisories/GHSA-w3gc-668g-rf8f"}
        ]})
    }

    const DEPS_MD: &str = "# Dependency check\n\n## Accepted advisories\n\n### Cargo\n\n- RUSTSEC-2024-0436, `paste`.\n\n### npm\n\n- GHSA-ghv9-86vm-4v8m and GHSA-w3gc-668g-rf8f, `cross-spawn`.\n\n### Gradle\n\n- GHSA-r937-wjx7-w2jp, a Gradle library's, not npm's.\n\n## Workarounds\n\n- GHSA-aaaa-bbbb-cccc, named here, not accepted.\n";

    #[test]
    fn every_advisory_npm_reports_is_read_with_its_package() {
        let found = reported(&npm(json!({
            "cross-spawn": cross_spawn(),
            "eslint": {"name": "eslint", "via": ["cross-spawn"]}
        })))
        .expect("read");
        assert_eq!(
            found,
            pairs(&[
                ("GHSA-ghv9-86vm-4v8m", "cross-spawn"),
                ("GHSA-w3gc-668g-rf8f", "cross-spawn")
            ])
        );
    }

    #[test]
    fn an_advisory_without_a_ghsa_id_is_read_by_its_address_or_number() {
        let found = reported(&npm(json!({
            "a": {"name": "a", "via": [{"source": 7, "name": "a", "url": "https://npmjs.com/advisories/7"}]},
            "b": {"name": "b", "via": [{"source": 8, "name": "b"}]}
        })))
        .expect("read");
        let ids: Vec<&str> = found.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["https://npmjs.com/advisories/7", "npm 8"]);
    }

    #[test]
    fn an_id_of_another_form_is_accepted_as_the_red_line_prints_it() {
        let known = accepted(
            "## Accepted advisories\n\n### npm\n\n- https://npmjs.com/advisories/70, `a`.\n- npm 8, `b`.\n",
        )
        .expect("read");
        for (id, held) in [
            ("https://npmjs.com/advisories/70", true),
            ("https://npmjs.com/advisories/7", false),
            ("npm 8", true),
            ("npm 80", false),
            ("", false),
        ] {
            assert_eq!(known.holds(id), held, "{id}");
        }
        assert!(known.ids.is_empty(), "{:?}", known.ids);
    }

    #[test]
    fn a_clean_answer_reads_none_a_failed_one_is_refused() {
        assert!(reported(&npm(json!({}))).expect("read").is_empty());
        let failed = reported(&json!({"error": {"summary": "getaddrinfo ENOTFOUND"}}).to_string())
            .expect_err("failed");
        assert!(failed.to_string().contains("ENOTFOUND"));
    }

    #[test]
    fn the_accepted_ids_are_the_accepted_advisories_npm_ones_alone() {
        assert_eq!(
            accepted(DEPS_MD).expect("read").ids,
            ["GHSA-ghv9-86vm-4v8m", "GHSA-w3gc-668g-rf8f"]
        );
        let none = accepted("# Dependency check\n").expect_err("no section");
        assert!(format!("{none:#}").contains("Accepted advisories"));
        let no_npm =
            accepted("# Dependency check\n\n## Accepted advisories\n\n- GHSA-ghv9-86vm-4v8m\n")
                .expect_err("no npm part");
        assert!(format!("{no_npm:#}").contains("### npm"));
    }

    #[test]
    fn green_while_only_accepted_remain_red_on_a_new_one_an_ended_one_named() {
        let known = accepted(DEPS_MD).expect("read");
        let only = verdict(
            &reported(&npm(json!({"cross-spawn": cross_spawn()}))).expect("read"),
            &known,
        );
        assert!(only.fresh.is_empty());
        assert_eq!(only.kept.len(), 2);
        assert!(only.gone.is_empty());
        let fresh = verdict(
            &reported(&npm(json!({"minimatch": {"name": "minimatch", "via": [
                {"source": 3, "name": "minimatch", "url": "https://github.com/advisories/GHSA-3924-r96c-gp9w"}
            ]}})))
            .expect("read"),
            &known,
        );
        assert_eq!(fresh.fresh, pairs(&[("GHSA-3924-r96c-gp9w", "minimatch")]));
        assert_eq!(fresh.gone, ["GHSA-ghv9-86vm-4v8m", "GHSA-w3gc-668g-rf8f"]);
    }

    #[test]
    fn a_cargo_id_is_named_with_its_crate_and_lock_an_npm_id_with_its_package() {
        assert_eq!(
            named(
                &pairs(&[("RUSTSEC-2026-0001", "a-crate")]),
                Some("e2e/Cargo.lock")
            ),
            ["RUSTSEC-2026-0001 (a-crate) in e2e/Cargo.lock"]
        );
        assert_eq!(
            named(&pairs(&[("GHSA-3924-r96c-gp9w", "minimatch")]), None),
            ["GHSA-3924-r96c-gp9w (minimatch)"]
        );
    }

    #[test]
    fn an_answer_with_no_report_keeps_why_its_first_300_bytes_and_its_errors() {
        let stdout = format!("<html>{}", "x".repeat(400));
        let lines = unanswered(
            "Cargo.lock",
            "Unexpected token",
            stdout.as_bytes(),
            "    Fetching advisory database\nerror: couldn't fetch\n",
        );
        assert_eq!(lines[0], "Cargo.lock: no answer: Unexpected token");
        assert_eq!(
            lines[1],
            format!("  its answer began: \"<html>{}\"", "x".repeat(294))
        );
        assert_eq!(
            lines[2..],
            [
                "      Fetching advisory database",
                "  error: couldn't fetch"
            ]
        );
        assert_eq!(
            unanswered("npm", "spawn npm ENOENT", b"", ""),
            ["npm: no answer: spawn npm ENOENT"]
        );
    }

    #[test]
    fn a_ghsa_id_is_its_three_groups_of_four() {
        assert_eq!(
            ghsa_ids("see GHSA-ghv9-86vm-4v8m, not GHSA-XXXX-1234-abcd nor GHSA-ab-cd"),
            ["GHSA-ghv9-86vm-4v8m"]
        );
    }
}
