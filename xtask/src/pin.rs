//! `pin`: shared CI's crate at a hash brought into ci/shared/, and the hash
//! named in xtask/pin. This template ships its copy, since shared CI's repo
//! is private (docs/testing.md, Shared CI); xtask/ builds it by path. From
//! the project's repo, with shared CI's repo on this Mac (SHARED_CI_REPO,
//! else ~/Developer/shared-ci):
//!
//!   cargo xtask pin <hash> [<tag>]
//!
//! The copy is the crate alone: its Cargo.toml, README.md and src/;
//! tests/scripts.rs holds the copy to the pin. Then xtask/Cargo.lock:
//! `cargo update --manifest-path xtask/Cargo.toml -p shared-ci`. This word
//! runs from the copy it replaces: where that copy no longer builds, the
//! same files come by hand (docs/testing.md).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

/// What the copy holds of shared CI's tree.
const COPIED: &[&str] = &["Cargo.toml", "README.md", "src"];

/// A refusal: its exit code (2 a wrong ask, 1 a failure) and why.
type Refused = (u8, String);

/// `git -C <repo> <args>`'s output, trimmed; `None` where it failed.
fn git(repo: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The project's root, by git; `None` outside its repo.
pub fn root() -> Option<PathBuf> {
    git(Path::new("."), &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

/// xtask/pin's line: the full hash, then the tag where there is one.
fn pin_line(full: &str, tag: Option<&str>) -> String {
    match tag {
        Some(tag) => format!("{full} {tag}\n"),
        None => format!("{full}\n"),
    }
}

/// `hash` of `shared` (and `tag`, which must be it) copied into `root`'s
/// ci/shared/, its pin written; the full hash.
fn pin(root: &Path, shared: &Path, hash: &str, tag: Option<&str>) -> Result<String, Refused> {
    let full = git(
        shared,
        &["rev-parse", "-q", "--verify", &format!("{hash}^{{commit}}")],
    )
    .ok_or_else(|| {
        (
            2,
            format!("{hash} is not in {}: fetch it first", shared.display()),
        )
    })?;
    if let Some(tag) = tag {
        let tagged = git(
            shared,
            &[
                "rev-parse",
                "-q",
                "--verify",
                &format!("refs/tags/{tag}^{{commit}}"),
            ],
        );
        if tagged.as_deref() != Some(full.as_str()) {
            return Err((
                2,
                format!("the tag {tag} is not {full} in {}", shared.display()),
            ));
        }
    }
    let copy = root.join("ci/shared");
    let failed = |what: &str, e: &dyn std::fmt::Display| (1, format!("{what}: {e}"));
    if copy.exists() {
        fs::remove_dir_all(&copy).map_err(|e| failed(&copy.display().to_string(), &e))?;
    }
    fs::create_dir_all(&copy).map_err(|e| failed(&copy.display().to_string(), &e))?;
    let mut archive = Command::new("git")
        .arg("-C")
        .arg(shared)
        .args(["archive", &full, "--"])
        .args(COPIED)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| failed("git archive", &e))?;
    let unpacked = archive
        .stdout
        .take()
        .ok_or_else(|| (1, "git archive: no output".to_string()))
        .and_then(|tree| {
            // `-m`: the files dated now, not at their commit, so cargo rebuilds xtask.
            Command::new("tar")
                .args(["-x", "-m"])
                .arg("-C")
                .arg(&copy)
                .stdin(tree)
                .status()
                .map_err(|e| failed("tar", &e))
        });
    let archived = archive.wait().map_err(|e| failed("git archive", &e))?;
    if !archived.success() || !unpacked?.success() {
        return Err((1, format!("{full} not copied into {}", copy.display())));
    }
    let pin_file = root.join("xtask/pin");
    fs::write(&pin_file, pin_line(&full, tag))
        .map_err(|e| failed(&pin_file.display().to_string(), &e))?;
    Ok(full)
}

/// Shared CI's repo on this Mac: SHARED_CI_REPO, else ~/Developer/shared-ci.
fn shared_repo() -> Result<PathBuf, Refused> {
    if let Ok(repo) = std::env::var("SHARED_CI_REPO") {
        return Ok(PathBuf::from(repo));
    }
    std::env::var("HOME")
        .map(|home| Path::new(&home).join("Developer/shared-ci"))
        .map_err(|_| (2, "no SHARED_CI_REPO and no HOME".to_string()))
}

/// `pin <hash> [<tag>]`: the copy brought and its pin written, or why not.
pub fn run(args: &[String]) -> ExitCode {
    let (hash, tag) = match args {
        [hash] => (hash.as_str(), None),
        [hash, tag] => (hash.as_str(), Some(tag.as_str())),
        _ => {
            eprintln!("usage: cargo xtask pin <hash> [<tag>], from the project's repo");
            return ExitCode::from(2);
        }
    };
    let pinned = root()
        .ok_or_else(|| (2, "not in the project's repo".to_string()))
        .and_then(|root| Ok((root, shared_repo()?)))
        .and_then(|(root, shared)| pin(&root, &shared, hash, tag));
    match pinned {
        Ok(full) => {
            let tagged = tag.map(|tag| format!(" ({tag})")).unwrap_or_default();
            println!("cargo xtask pin: ci/shared/ at {full}{tagged}");
            ExitCode::SUCCESS
        }
        Err((code, why)) => {
            eprintln!("cargo xtask pin: {why}");
            ExitCode::from(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder of this test's own, gone at its end.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("xtask-pin-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("a scratch folder");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Every test commit's date, long before any build of the copy.
    const OLD_COMMIT: &str = "2001-01-01T00:00:00Z";

    fn git_in(repo: &Path, args: &[&str]) {
        let done = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
            .args(args)
            .env("GIT_AUTHOR_DATE", OLD_COMMIT)
            .env("GIT_COMMITTER_DATE", OLD_COMMIT)
            .output()
            .expect("git runs");
        assert!(done.status.success(), "git {args:?}: {done:?}");
    }

    /// A shared CI of two commits, the first tagged: its crate's files and
    /// one the copy leaves out; the first commit's full hash.
    fn shared_ci(at: &Path) -> String {
        fs::create_dir_all(at.join("src")).expect("src");
        git_in(at, &["init", "-q"]);
        fs::write(at.join("Cargo.toml"), "[package]\n").expect("written");
        fs::write(at.join("README.md"), "first\n").expect("written");
        fs::write(at.join("src/lib.rs"), "// first\n").expect("written");
        fs::write(at.join("CHANGELOG.md"), "left out\n").expect("written");
        git_in(at, &["add", "."]);
        git_in(at, &["commit", "-q", "-m", "first"]);
        git_in(at, &["tag", "v1.0.0"]);
        let first = git(at, &["rev-parse", "HEAD"]).expect("a hash");
        fs::write(at.join("README.md"), "second\n").expect("written");
        git_in(at, &["commit", "-q", "-am", "second"]);
        first
    }

    #[test]
    fn a_hash_is_copied_alone_and_named_in_the_pin() {
        let scratch = Scratch::new("copied");
        let shared = scratch.0.join("shared-ci");
        let root = scratch.0.join("project");
        let first = shared_ci(&shared);
        fs::create_dir_all(root.join("xtask")).expect("xtask");
        fs::create_dir_all(root.join("ci/shared/src")).expect("an old copy");
        fs::write(root.join("ci/shared/src/old.rs"), "// gone\n").expect("written");

        let full = pin(&root, &shared, &first[..10], Some("v1.0.0")).expect("pinned");
        assert_eq!(full, first);
        assert_eq!(
            fs::read_to_string(root.join("xtask/pin")).expect("the pin"),
            format!("{first} v1.0.0\n")
        );
        assert_eq!(
            fs::read_to_string(root.join("ci/shared/README.md")).expect("copied"),
            "first\n"
        );
        assert!(root.join("ci/shared/src/lib.rs").exists());
        assert!(!root.join("ci/shared/src/old.rs").exists());
        assert!(!root.join("ci/shared/CHANGELOG.md").exists());
    }

    #[test]
    fn the_copy_is_newer_than_a_build_before_it_so_cargo_rebuilds() {
        let scratch = Scratch::new("fresh");
        let shared = scratch.0.join("shared-ci");
        let root = scratch.0.join("project");
        let first = shared_ci(&shared);
        fs::create_dir_all(root.join("xtask")).expect("xtask");
        let before = std::time::SystemTime::now() - std::time::Duration::from_secs(60);

        pin(&root, &shared, &first, None).expect("pinned");
        let copied = fs::metadata(root.join("ci/shared/src/lib.rs"))
            .and_then(|m| m.modified())
            .expect("a modified time");
        assert!(copied > before, "the copy keeps its commit's time");
    }

    #[test]
    fn an_unknown_hash_or_a_tag_on_another_is_refused_and_nothing_moves() {
        let scratch = Scratch::new("refused");
        let shared = scratch.0.join("shared-ci");
        let root = scratch.0.join("project");
        shared_ci(&shared);
        let newest = git(&shared, &["rev-parse", "HEAD"]).expect("a hash");
        fs::create_dir_all(root.join("ci/shared")).expect("a copy");
        fs::write(root.join("ci/shared/README.md"), "kept\n").expect("written");

        let unknown = pin(&root, &shared, "0123456789abcdef", None);
        assert!(matches!(unknown, Err((2, ref why)) if why.contains("fetch it first")));
        let other = pin(&root, &shared, &newest, Some("v1.0.0"));
        assert!(matches!(other, Err((2, ref why)) if why.contains("the tag v1.0.0")));
        assert_eq!(
            fs::read_to_string(root.join("ci/shared/README.md")).expect("kept"),
            "kept\n"
        );
    }

    #[test]
    fn the_pins_line_names_its_tag_where_there_is_one() {
        assert_eq!(pin_line("abc", Some("v1.0.0")), "abc v1.0.0\n");
        assert_eq!(pin_line("abc", None), "abc\n");
    }
}
