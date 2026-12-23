//! Gradle's own advisories: the version each tracked
//! `gradle-wrapper.properties` starts, asked of OSV (osv.dev), which holds
//! Gradle's published advisories and matches their ranges itself. The
//! wrapper's Gradle alone, not the build's plugins and libraries.

use std::{fs, path::Path};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::{advisories::text, git::git};

/// OSV's question: a package at a version, its answer that version's
/// advisories.
pub const OSV: &str = "https://api.osv.dev/v1/query";

/// Gradle's name there.
const PACKAGE: &str = "org.gradle:gradle-core";

/// Every tracked wrapper, from the root.
pub fn wrappers(root: &Path) -> Result<Vec<String>> {
    let listed = git(root, &["ls-files", "--", "*gradle-wrapper.properties"])?;
    Ok(listed
        .lines()
        .filter(|file| !file.is_empty())
        .map(str::to_owned)
        .collect())
}

/// The version a wrapper starts.
pub fn version(root: &Path, wrapper: &str) -> Result<String> {
    let properties =
        fs::read_to_string(root.join(wrapper)).with_context(|| format!("{wrapper} not read"))?;
    version_in(&properties).context("no Gradle version in its distributionUrl")
}

/// The version in a wrapper's `distributionUrl`
/// (`…/gradle-9.9.4-bin.zip`): a digit first, so no other text is asked
/// about and answered with none.
fn version_in(properties: &str) -> Option<String> {
    let url = properties.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "distributionUrl").then(|| value.trim())
    })?;
    let name = url.rsplit('/').next()?.strip_prefix("gradle-")?;
    let version = name
        .strip_suffix("-bin.zip")
        .or_else(|| name.strip_suffix("-all.zip"))?;
    (version.starts_with(|c: char| c.is_ascii_digit())
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
    .then(|| version.to_owned())
}

/// The question for a version.
pub fn question(version: &str) -> String {
    json!({"package": {"ecosystem": "Maven", "name": PACKAGE}, "version": version}).to_string()
}

/// The ids OSV answers with, each its GitHub one where it has one, the
/// withdrawn left out; `{}` is none.
pub fn found(answer: &str) -> Result<Vec<String>> {
    let answer: Value = serde_json::from_str(answer)?;
    let Some(fields) = answer.as_object() else {
        bail!("not an object");
    };
    if let Some(message) = fields.get("message") {
        bail!("{}", text(message));
    }
    if fields.contains_key("next_page_token") {
        bail!("more than one page of advisories");
    }
    let mut ids: Vec<String> = Vec::new();
    for advisory in answer["vulns"].as_array().into_iter().flatten() {
        if !advisory["withdrawn"].is_null() {
            continue;
        }
        let id = advisory["aliases"]
            .as_array()
            .into_iter()
            .flatten()
            .chain([&advisory["id"]])
            .filter_map(Value::as_str)
            .find(|id| id.starts_with("GHSA-"))
            .map_or_else(|| text(&advisory["id"]), str::to_owned);
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrappers_version_is_its_distributions() {
        let of = |url: &str| version_in(&format!("distributionBase=X\ndistributionUrl={url}\n"));
        let at = "https\\://services.gradle.org/distributions/";
        assert_eq!(
            of(&format!("{at}gradle-9.9.4-bin.zip")).as_deref(),
            Some("9.9.4")
        );
        assert_eq!(
            of(&format!("{at}gradle-9.10.0-rc-1-all.zip")).as_deref(),
            Some("9.10.0-rc-1")
        );
        assert_eq!(of(&format!("{at}gradle-latest-bin.zip")), None);
        assert_eq!(of(&format!("{at}other.zip")), None);
        assert_eq!(version_in("distributionBase=X\n"), None);
    }

    #[test]
    fn an_answer_is_read_by_its_github_ids() {
        let answer = r#"{"vulns": [
            {"id": "GRADLE-2026-0014", "aliases": ["CVE-2026-1", "GHSA-586q-8676-p43g"]},
            {"id": "GHSA-586q-8676-p43g"},
            {"id": "GRADLE-2026-0099"},
            {"id": "GRADLE-2026-0098", "withdrawn": "2026-12-01T00:00:00Z"}
        ]}"#;
        assert_eq!(
            found(answer).expect("read"),
            ["GHSA-586q-8676-p43g", "GRADLE-2026-0099"]
        );
        assert!(found("{}").expect("read").is_empty());
        for bad in [
            "",
            "[]",
            r#"{"code": 3, "message": "invalid"}"#,
            r#"{"vulns": [], "next_page_token": "x"}"#,
        ] {
            assert!(found(bad).is_err(), "{bad}");
        }
    }
}
