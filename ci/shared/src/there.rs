//! A commit taken to a repo on another Mac, one way for the lanes, the full
//! run and the pictures: the repo's path, the hash pushed under a ref that
//! only carries it (or fetched there), and the shell line that checks it
//! out, refused where a run holds a lock there.

use std::path::Path;

use crate::{git, running, steps};

/// How a hash gets to the repo there.
#[derive(Debug, Clone, Copy)]
pub(crate) enum By {
    /// Pushed from here (`pushed`) as `refs/<its name>/<hash>`.
    Ref(&'static str),
    /// Fetched there from its origin where it is missing.
    Origin,
}

/// `text` as it is where no shell reads more in it, else why not.
pub(crate) fn plain(what: &str, text: &str) -> Result<(), String> {
    if steps::plain(text, ":/.-_@") {
        Ok(())
    } else {
        Err(format!(
            "the {what} {text} has a character a shell would read"
        ))
    }
}

/// The project's repo on the Mac `mac` (its ssh host): the run origin's
/// path where the run origin is on that Mac, else `Developer/<name>-ci`.
pub(crate) fn repo_on(run_origin: Option<&str>, name: &str, mac: &str) -> Result<String, String> {
    let repo = run_origin
        .and_then(|origin| origin.split_once(':'))
        .filter(|(host, _)| *host == mac)
        .map_or_else(
            || format!("Developer/{name}-ci"),
            |(_, repo)| repo.to_owned(),
        );
    plain("repo", &repo)?;
    Ok(repo)
}

/// `hash` pushed to `repo` on `host` under its carrying ref.
pub(crate) fn pushed(
    root: &Path,
    host: &str,
    repo: &str,
    hash: &str,
    name: &str,
) -> Result<(), String> {
    let to = format!("{host}:{repo}");
    git::git(
        root,
        &["push", "-q", &to, &format!("{hash}:refs/{name}/{hash}")],
    )
    .map(drop)
    .map_err(|error| {
        format!("the hash not pushed to {to} (made once: ssh {host} git init {repo}): {error:#}")
    })
}

/// The shell line there that goes into `repo` and checks `hash` out: ended
/// with `running::BUSY` where a run holds a lock, the carrying ref gone
/// either way. `first`, a command of its own, runs before the checkout,
/// under no run.
pub(crate) fn checkout(repo: &str, hash: &str, by: By, first: Option<&str>) -> String {
    let free = running::free_there();
    let first = first
        .map(|first| format!("{first} && "))
        .unwrap_or_default();
    let out = format!("{first}git checkout -q --force --detach {hash}");
    match by {
        By::Ref(name) => format!(
            "cd {repo} && {{ ( {free} && {out} ); checked=$?; git update-ref -d refs/{name}/{hash}; [ $checked = 0 ] || exit $checked; }}"
        ),
        By::Origin => format!(
            "cd {repo} && {free} && {{ git cat-file -e '{hash}^{{commit}}' 2>/dev/null || git fetch -q origin; }} && {out}"
        ),
    }
}

/// What is said where a run holds a lock in `repo` on `host`.
pub(crate) fn busy(host: &str, repo: &str) -> String {
    format!("a run holds a lock in {host}:{repo}: start this one after it")
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path, process::Command};

    use super::*;

    #[test]
    fn the_repo_is_the_run_origins_on_its_own_mac() {
        let origin = Some("m1:Developer/elsewhere");
        let there = |origin, mac| repo_on(origin, "demo", mac);
        assert_eq!(there(origin, "m1").as_deref(), Ok("Developer/elsewhere"));
        assert_eq!(there(origin, "m5").as_deref(), Ok("Developer/demo-ci"));
        let folder = Some("../runs");
        assert_eq!(there(folder, "m1").as_deref(), Ok("Developer/demo-ci"));
        assert_eq!(there(None, "m5").as_deref(), Ok("Developer/demo-ci"));
        assert!(there(Some("m1:a b;rm"), "m1").is_err());
    }

    /// The line as zsh, the other Mac's login shell, runs it: checked out
    /// where no lock's file is there or held, refused where one is held,
    /// failed where the hash is not there; the ref gone each time.
    #[test]
    fn a_hash_is_checked_out_under_zsh_or_refused_and_its_ref_is_gone() {
        let at = std::env::temp_dir().join(format!("there-checkout-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        fs::create_dir_all(&at).expect("a folder");
        let git = |args: &[&str]| git::git(&at, args).expect("git");
        git(&["init", "-q"]);
        let named = ["-c", "user.name=t", "-c", "user.email=t@localhost"];
        git(&[&named[..], &["commit", "-q", "--allow-empty", "-m", "one"]].concat());
        let one = git(&["rev-parse", "HEAD"]);
        git(&[&named[..], &["commit", "-q", "--allow-empty", "-m", "two"]].concat());
        let two = git(&["rev-parse", "HEAD"]);
        let checked = |hash: &str| {
            git(&["update-ref", &format!("refs/lanes/{hash}"), &two]);
            let line = checkout(&at.display().to_string(), hash, By::Ref("lanes"), None);
            let status = Command::new("zsh")
                .args(["-c", &format!("{line} && exit 7")])
                .status()
                .expect("zsh runs");
            assert_eq!(git(&["for-each-ref", "refs/lanes"]), "", "{hash}");
            status.code()
        };
        assert_eq!(checked(&one), Some(7));
        assert_eq!(git(&["rev-parse", "HEAD"]), one);

        let locks = at.join("target/e2e/running");
        fs::create_dir_all(&locks).expect("the locks' folder");
        let held = fs::File::create(locks.join("a.lock")).expect("a lock");
        assert_eq!(checked(&two), Some(running::BUSY));
        assert_eq!(git(&["rev-parse", "HEAD"]), one, "checked out under a run");
        drop(held);
        assert_eq!(checked(&two), Some(7));
        assert_ne!(checked(&"0".repeat(40)), Some(7));
        assert!(Path::new(&at).exists());
        fs::remove_dir_all(&at).expect("cleaned");
    }
}
