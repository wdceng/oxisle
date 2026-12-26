//! `scan`: the site scanned, as a visitor's browser never would, by two
//! scanners in Docker, from the project's repo, on the maintainer's word.
//!
//! A throwaway site started by the project's `site_command` (built, its
//! database fresh, bound on 127.0.0.1, where Docker reaches it at
//! host.docker.internal; it runs until a TERM), its files and its log in
//! `target/security/`, its port refused where something already listens on
//! it. Signed in as the scan's admin (`sign-in`) where the settings say so,
//! its cookie put in place of `${SCAN_COOKIE}` in the copy of ZAP's plan ZAP
//! runs (the plan's replacer rule; a signed-in plan without it refused);
//! then ZAP's plan, `security/zap.yaml`, and Nuclei's templates under the config
//! here, one after the other, each by its image's digest. The scan fails
//! where a scanner wrote no report, an unreadable one, or failed, where ZAP
//! raised a High or a rule the plan fails, where an attack of the plan
//! never ran, broke or was cut by its time limit, where the session did not
//! last, where Nuclei skipped the site, lost it on more than 10 requests, or
//! left matches out of its report, where the site answered a 5xx, where a
//! form got no post, where one of our forged posts got another answer or the
//! site's log lacks a refusal line for each refused one, and where
//! `security/probes.sh` failed. Its line in the results log on every way out
//! once the site is started. Exits 1 red or refused, 2 on a wrong call, 130
//! stopped. `E2E_BUILT=1` is the site script's own.

use std::{
    collections::BTreeSet,
    env,
    ffi::OsString,
    fmt,
    fs::{self, File},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use serde_json::Value;

use crate::{
    Forged, Scan, Settings, Site,
    advisories::text,
    git::{self, git},
    log::{self, Verdict},
    nextest::text_of,
    sign_in::{self, Signed},
    site,
    steps::{self, Outcome},
    words,
};

/// The scanners by tag and digest, since a tag is rebuilt in place (ZAP's
/// monthly), and the templates by their tag and its commit, since a tag can
/// be moved.
const ZAP_IMAGE: &str = "ghcr.io/zaproxy/zaproxy:2.17.1@sha256:d0fa70b1d435b883ed66ab97f8b50a5406dc75e9fbaeef80a8884293c8f9437c";
const NUCLEI_IMAGE: &str = "projectdiscovery/nuclei:v3.11.1@sha256:582d5546902e67052097cb2d07296c642d50a1afc5e44623cb038845df9a32eb";
const TEMPLATES_TAG: &str = "v10.5.4";
const TEMPLATES_COMMIT: &str = "e7a2f7f0267cc447568b0463bf398a85685e6793";
/// Where the templates are cloned from where they are missing.
const TEMPLATES_REPO: &str = "https://github.com/projectdiscovery/nuclei-templates.git";

/// The text in ZAP's plan the scan's cookie takes the place of, in the copy
/// ZAP runs: the project's replacer rule, which keeps it off every path that
/// would end the session (ZAP's browsers submit forms its excludePaths
/// leave out, 2026-12-18).
const COOKIE: &str = "${SCAN_COOKIE}";

/// A refused forged post's distance from the one before, so a site that
/// logs one refusal a second logs each.
const REFUSAL_GAP: Duration = Duration::from_millis(1100);

/// ZAP's plan: its text and the rules the verdict reads.
struct Plan {
    text: String,
    rules: ZapRules,
}

/// Nuclei's config, one for every project: signed out, http alone, the
/// templates that harm or never end left out, the site never dropped on its
/// errors (a few timeouts dropped it whole): the lost count judges them.
/// Akamai's cache poisoning out too: 204 connections at once, some of them
/// lost, and no match in Nuclei 3.11.1 even where a server gives the answer
/// it looks for (probed 2026-12-25); tried again with the next Nuclei.
const NUCLEI_CONFIG: &str = "\
disable-update-check: true
no-interactsh: true
type:
  - http
exclude-tags:
  - dos
  - fuzz
  - local
  - bruteforce
  - txt-service
  - intrusive
exclude-templates:
  - /templates/http/cves/2019/CVE-2019-14696.yaml
  - /templates/http/cves/2021/CVE-2021-28164.yaml
  - /templates/http/miscellaneous/crypto-address-detect.yaml
  - /templates/http/misconfiguration/akamai/akamai-s3-cache-poisoning.yaml
  - /templates/http/vulnerabilities/wp-functions-php-disclosure.yaml
timeout: 20
no-mhe: true
exclude-id:
  - ds-store-file
  - weak-csp-detect
";

/// Past this many requests lost to the network, Nuclei's zero is no verdict.
const LOST_LIMIT: usize = 10;
/// The templates whose requests never end their headers: they time out by
/// design (processmaker's plain GET of the home page left out with it).
const BY_DESIGN: [&str; 4] = [
    "/CVE-2019-12987.yaml",
    "/CVE-2019-12988.yaml",
    "/dionaea-http-honeypot-detect.yaml",
    "/processmaker-lfi.yaml",
];
/// The errors that mean the site did not answer (`port closed or filtered`
/// Nuclei 3.11's word for a refused connection).
const NETWORK: [&str; 8] = [
    "i/o timeout",
    "deadline exceeded",
    "could not connect",
    "connection refused",
    "connection reset",
    "context cancel",
    "port closed or filtered",
    "EOF",
];
/// The rate limits raised past what the attacks send, small enough for a
/// bucket refilled every half hour (the test says why).
const RAISED: &str = "10000000";
/// The line the site logs for each cross-site post it refuses.
const REFUSED_LINE: &str = "cross-site post refused";
/// How long the site script may take to build and start the site.
const START_LIMIT: Duration = Duration::from_secs(30 * 60);

/// What a scan would leave running if it ended by a panic: its site's
/// process and its containers, seen to by `left_behind`.
static LEFT: Mutex<Option<(u32, [String; 2])>> = Mutex::new(None);

/// The word `scan`.
pub fn scan(settings: &Settings, args: &[OsString]) -> Result<u8> {
    if args.len() != 1 {
        eprintln!("usage: cargo xtask scan, from the project's repo");
        return Ok(2);
    }
    let root = match git::root_for("scan") {
        Ok(root) => root,
        Err(code) => return Ok(code),
    };
    let Some(scan) = settings.scan else {
        return Ok(words::missing("scan", "scan", "scan"));
    };
    let Some(site) = settings.site else {
        return Ok(words::missing("scan", "site", "site"));
    };
    if settings.site_command.is_empty() {
        return Ok(words::missing("scan", "site command", "site_command"));
    }
    match ready(scan.port) {
        Ok(()) => {}
        Err(why) if why == crate::lanes::STOPPED => return Ok(130),
        Err(why) => {
            eprintln!("shared-ci scan: {why}");
            return Ok(1);
        }
    }
    let plan = text_of(&root.join("security/zap.yaml"));
    let rules = match &plan {
        Some(plan) => zap_rules(plan),
        None => Err("no security/zap.yaml".to_owned()),
    };
    let rules = match rules {
        Ok(rules) => rules,
        Err(why) => {
            eprintln!("shared-ci scan: {why}");
            return Ok(1);
        }
    };
    let plan = plan.unwrap_or_default();
    if scan.sign_in.is_some() && !plan.contains(COOKIE) {
        eprintln!(
            "shared-ci scan: security/zap.yaml has no replacer rule with {COOKIE}, which a signed-in scan needs (README, The scan)"
        );
        return Ok(1);
    }
    let lane = root.join("target/security");
    fs::create_dir_all(&lane).with_context(|| format!("{} not made", lane.display()))?;
    let pid = std::process::id();
    let mut run = Running {
        settings,
        hash: git::short(&root, "HEAD")?,
        branch: log::branch_of(Some(&root)),
        boxes: [
            format!("{}-scan-zap-{pid}", settings.name),
            format!("{}-scan-nuclei-{pid}", settings.name),
        ],
        site: None,
        said: false,
        code: 2,
    };
    let ended = run.go(&root, &lane, &scan, &site, &Plan { text: plan, rules });
    run.code = *ended.as_ref().unwrap_or(&2);
    ended
}

/// The site and the containers a panic left, stopped and removed: the
/// panic hook's, which ends the process before any drop.
pub fn left_behind() {
    let left = LEFT.lock().ok().and_then(|mut left| left.take());
    if let Some((site, boxes)) = left {
        removed(&boxes);
        steps::stop_tree(site);
    }
}

/// The site's port, Docker, the images and the templates ready, a missing
/// image pulled and missing templates cloned, else what is not; the port
/// first, before any long fetch.
fn ready(port: u16) -> Result<(), String> {
    site::ports_free(&[port])?;
    if !steps::on_path("docker") {
        return Err(
            "docker is not on the PATH (over ssh, a login shell has it: ssh <mac> 'bash -lc \"cargo xtask scan\"')"
                .to_owned(),
        );
    }
    if !steps::quiet("docker", &["info"]) {
        return Err("Docker is not running: start Docker Desktop (docs/docker.md)".to_owned());
    }
    let inspected = |image: &str| {
        steps::command("docker")
            .args(["image", "inspect", image])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    for image in [ZAP_IMAGE, NUCLEI_IMAGE] {
        if inspected(image) {
            continue;
        }
        println!("shared-ci scan: pulling {image}");
        let pulled = steps::must(steps::command("docker").args(["pull", "-q", image]));
        let why = match pulled {
            Err(why) if why == steps::STOPPED => return Err(why),
            Err(why) => why,
            Ok(_) if inspected(image) => continue,
            Ok(_) => "not there after it".to_owned(),
        };
        return Err(format!("no {image} in Docker, and its pull failed: {why}"));
    }
    let templates = templates().map_err(|error| format!("{error:#}"))?;
    if !templates.exists() {
        println!(
            "shared-ci scan: cloning Nuclei's templates at {TEMPLATES_TAG} into {}",
            templates.display()
        );
        let cloned = steps::must(
            steps::command("git")
                .args([
                    "clone",
                    "-q",
                    "--depth",
                    "1",
                    "--branch",
                    TEMPLATES_TAG,
                    "--",
                ])
                .arg(TEMPLATES_REPO)
                .arg(&templates),
        );
        if let Err(why) = cloned {
            // A clone cut short leaves no half folder for the next scan.
            let _ = fs::remove_dir_all(&templates);
            if why == steps::STOPPED {
                return Err(why);
            }
            return Err(format!(
                "no Nuclei templates at {}, and their clone failed: {why}",
                templates.display()
            ));
        }
    }
    if !templates.is_dir() {
        return Err(format!(
            "no Nuclei templates at {} (docs/prerequisites.md, the scan)",
            templates.display()
        ));
    }
    let at = git(&templates, &["rev-parse", "HEAD"]).unwrap_or_default();
    if at != TEMPLATES_COMMIT {
        return Err(format!(
            "Nuclei's templates at {} are at {}, not {TEMPLATES_TAG}'s {TEMPLATES_COMMIT} (docs/prerequisites.md, the scan)",
            templates.display(),
            if at.is_empty() { "no commit" } else { &at }
        ));
    }
    Ok(())
}

/// The templates' folder: `E2E_NUCLEI_TEMPLATES`, else the tag's beside home.
fn templates() -> Result<PathBuf> {
    env::var_os("E2E_NUCLEI_TEMPLATES")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .map_or_else(
            || Ok(log::home()?.join(format!("nuclei-templates-{TEMPLATES_TAG}"))),
            Ok,
        )
}

/// A scan once its site is started: its containers, its site and its line
/// seen to on every way out.
struct Running<'a> {
    settings: &'a Settings,
    hash: String,
    branch: String,
    boxes: [String; 2],
    site: Option<Child>,
    said: bool,
    /// The exit it ends on, for a line that did not finish.
    code: u8,
}

impl Running<'_> {
    fn go(
        &mut self,
        root: &Path,
        lane: &Path,
        scan: &Scan,
        served: &Site,
        plan: &Plan,
    ) -> Result<u8> {
        let health = served.health;
        let own = format!("http://127.0.0.1:{}", scan.port);
        let target = format!("http://host.docker.internal:{}", scan.port);

        // The site, started by the project's command in a group of its own,
        // until a TERM.
        let named = self.settings.site_command.join(" ");
        let mut site = steps::project_command(root, self.settings.site_command)
            .context("no site command in the project's settings (site_command)")?;
        site.env("E2E_BINDING", "127.0.0.1")
            .env("RUST_LOG", "info,tower_http=debug")
            .stdin(Stdio::null())
            .process_group(0);
        for variable in scan.raised {
            site.env(variable, RAISED);
        }
        let started = site
            .spawn()
            .with_context(|| format!("{named} did not start"))?;
        if let Ok(mut left) = LEFT.lock() {
            *left = Some((started.id(), self.boxes.clone()));
        }
        self.site = Some(started);
        let deadline = Instant::now() + START_LIMIT;
        loop {
            if steps::stopped() {
                return Ok(130);
            }
            if let Some(child) = self.site.as_mut()
                && let Some(status) = child.try_wait()?
            {
                eprintln!("shared-ci scan: {named} ended ({status}) before the site was up");
                // Reaped: its pid is no longer its to signal.
                self.site = None;
                return Ok(1);
            }
            if site::answers(&own, health) {
                break;
            }
            if Instant::now() > deadline {
                eprintln!("shared-ci scan: the site not up on {own}{health} in 30 minutes");
                return Ok(1);
            }
            thread::sleep(Duration::from_secs(1));
        }

        // The site from inside a container, or the scanners would scan nothing.
        let docker_reaches = steps::command("docker")
            .args(["run", "--rm", "--entrypoint", "sh", NUCLEI_IMAGE, "-c"])
            .arg(format!(
                "wget -qO- -T 10 {}",
                log::quoted(&format!("{target}{health}"))
            ))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if steps::stopped() {
            return Ok(130);
        }
        if !docker_reaches {
            eprintln!("shared-ci scan: Docker does not reach {target} (docs/docker.md)");
            return Ok(1);
        }
        println!("the site up on {target}");

        // The session ZAP puts on every request, the admin's.
        let cookie = match scan.sign_in {
            None => None,
            Some(sign_in) => match sign_in::signed(root, scan, served, &sign_in) {
                Ok(Signed::Stopped) => return Ok(130),
                Ok(Signed::Cookie(cookie)) if signed_in(&own, sign_in.page, &cookie) => {
                    println!("signed in");
                    Some(cookie)
                }
                Ok(Signed::Cookie(_)) => {
                    eprintln!(
                        "shared-ci scan: the admin's cookie does not open {} (target/security/server.log)",
                        sign_in.page
                    );
                    return Ok(1);
                }
                Err(why) => {
                    eprintln!("shared-ci scan: {why}");
                    return Ok(1);
                }
            },
        };

        for report in [
            "zap.html",
            "zap.json",
            "zap.log",
            "zap-summary.json",
            "nuclei.jsonl",
            "nuclei-errors.jsonl",
        ] {
            let _ = fs::remove_file(lane.join(report));
        }
        // The plan ZAP runs, the cookie in its replacer rule; the plain plan
        // back once ZAP is done.
        let run_plan = match &cookie {
            Some(cookie) => plan.text.replace(COOKIE, cookie),
            None => plan.text.clone(),
        };
        fs::write(lane.join("zap.yaml"), run_plan).context("ZAP's plan not written")?;
        fs::write(lane.join("nuclei.yaml"), NUCLEI_CONFIG).context("nuclei.yaml not written")?;
        let server_log = lane.join("server.log");
        // The forms' posts counted from here on, never the sign-in's.
        let scan_from = text_of(&server_log).map_or(0, |log| log.lines().count());

        // ZAP, its container kept after its run for its log.
        let mut zap = steps::command("docker");
        zap.args(["run", "--name", &self.boxes[0], "-v"])
            .arg(format!("{}:/zap/wrk:rw", lane.display()))
            .args(["--add-host", "visitor.internal:host-gateway"]);
        zap.args([
            ZAP_IMAGE,
            "zap.sh",
            "-cmd",
            "-silent",
            "-autorun",
            "/zap/wrk/zap.yaml",
        ]);
        let zap_exit = scanned(&mut zap, &lane.join("zap.txt"), &self.boxes[0]);
        fs::write(lane.join("zap.yaml"), &plan.text).context("ZAP's plan not put back")?;
        let Some(zap_exit) = zap_exit? else {
            return Ok(130);
        };
        let kept = steps::command("docker")
            .arg("cp")
            .arg(format!("{}:/home/zap/.ZAP/zap.log", self.boxes[0]))
            .arg(lane.join("zap.log"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if !kept {
            eprintln!("ZAP's log not kept");
        }
        removed(&self.boxes[..1]);

        // Nuclei, its own exit kept: 0 whatever it found.
        let mut nuclei = steps::command("docker");
        nuclei
            .args(["run", "--rm", "--name", &self.boxes[1], "-v"])
            .arg(format!("{}:/templates:ro", templates()?.display()))
            .arg("-v")
            .arg(format!("{}:/out", lane.display()))
            .args([NUCLEI_IMAGE, "-u", &target, "-t", "/templates"])
            .args([
                "-config",
                "/out/nuclei.yaml",
                "-j",
                "-or",
                "-o",
                "/out/nuclei.jsonl",
            ])
            .args(["-nc", "-elog", "/out/nuclei-errors.jsonl"]);
        let Some(nuclei_exit) = scanned(&mut nuclei, &lane.join("nuclei.txt"), &self.boxes[1])?
        else {
            return Ok(130);
        };
        if steps::stopped() {
            return Ok(130);
        }

        let mut failed = false;
        let mut fail = |why: String| {
            eprintln!("{why}");
            failed = true;
        };
        println!();
        let alarms = match text_of(&lane.join("zap.json")) {
            Some(report) if !report.trim().is_empty() => {
                println!(
                    "ZAP's alerts, the plan's ignored and false positives left out (target/security/zap.html):"
                );
                match zap_alarms(&report, &plan.rules) {
                    Some(alarms) => {
                        if alarms > 0 {
                            fail(format!(
                                "ZAP raised {alarms} alerts that fail the scan: target/security/zap.html"
                            ));
                        }
                        alarms.to_string()
                    }
                    None => {
                        fail("ZAP's report could not be read: target/security/zap.json".to_owned());
                        "unread".to_owned()
                    }
                }
            }
            _ => {
                fail("ZAP wrote no report: target/security/zap.txt".to_owned());
                "no report".to_owned()
            }
        };
        match zap_exit {
            0 => {}
            2 => eprintln!("ZAP's plan ended with a warning: target/security/zap.txt"),
            code => fail(format!(
                "ZAP failed (exit {code}): target/security/zap.txt, zap.log"
            )),
        }
        // Its report says nothing of the attacks it never came to.
        let limits = attack_limits(&plan.text);
        let attacked = match text_of(&lane.join("zap.log")) {
            _ if limits.is_empty() => "",
            None => {
                fail("ZAP's log could not be read, nor whether its attacks were done: target/security/zap.log".to_owned());
                ", attacks unread"
            }
            Some(log) => {
                let attacks = attacks(&log, &limits);
                for rule in &attacks.short {
                    eprintln!(
                        "ZAP cut a rule at its own time limit, its other pages not attacked by it: {rule}"
                    );
                }
                if attacks.undone.is_empty() {
                    ""
                } else {
                    fail(format!(
                        "ZAP's attacks were not all done: {}: security/zap.yaml (target/security/zap.log)",
                        attacks.undone.join("; ")
                    ));
                    ", attacks not done"
                }
            }
        };
        // Where ZAP scans signed in, the line says whether its session held.
        let session = match (scan.sign_in.map(|sign_in| sign_in.page), &cookie) {
            (Some(page), Some(cookie)) if signed_in(&own, page, cookie) => {
                format!(", session held ({page} 200 after ZAP)")
            }
            (Some(_), Some(_)) => {
                fail("the session ended during ZAP's scan, its pages scanned signed out from then on: a path security/zap.yaml should exclude (target/security/server.log)".to_owned());
                ", session lost".to_owned()
            }
            _ => String::new(),
        };
        let nuclei_out = text_of(&lane.join("nuclei.txt")).unwrap_or_default();
        match text_of(&lane.join("nuclei.jsonl")) {
            None => fail("Nuclei wrote no report: target/security/nuclei.txt".to_owned()),
            Some(found) => match nuclei_findings(&found, scan.port) {
                None => fail(
                    "Nuclei's report could not be read: target/security/nuclei.jsonl".to_owned(),
                ),
                Some(reported) => {
                    if let Some(matched) = matches_found(&nuclei_out)
                        && reported < matched
                    {
                        fail(format!(
                            "Nuclei found {matched} matches, its report holds {reported}: target/security/nuclei.txt"
                        ));
                    }
                }
            },
        }
        if nuclei_exit != 0 {
            fail(format!(
                "Nuclei failed (exit {nuclei_exit}), its findings until then alone: target/security/nuclei.txt"
            ));
        }
        let skipped = format!(
            "Skipped host.docker.internal:{} from target list as found unresponsive",
            scan.port
        );
        if nuclei_out.contains(&skipped) {
            fail("Nuclei skipped the site as unresponsive, its checks cut short: run it again on a quiet Mac (target/security/nuclei.txt)".to_owned());
        }
        // Missing, it says nothing of what was lost.
        let lost = match text_of(&lane.join("nuclei-errors.jsonl"))
            .and_then(|errors| lost_requests(&errors, scan.port))
        {
            Some(lost) => {
                if lost > LOST_LIMIT {
                    fail(format!(
                        "Nuclei lost the site on {lost} requests, past {LOST_LIMIT}, its checks cut short: run it again on a quiet Mac"
                    ));
                }
                lost.to_string()
            }
            None => {
                fail(
                    "Nuclei's error log could not be read: target/security/nuclei-errors.jsonl"
                        .to_owned(),
                );
                "?".to_owned()
            }
        };

        let (broke, unreached) = match text_of(&server_log) {
            Some(log) => {
                let seen = reached(&log, scan_from, scan);
                if seen.broke > 0 {
                    fail(format!(
                        "the site answered {} requests with a 5xx: target/security/server.log",
                        seen.broke
                    ));
                }
                if seen.unreached > 0 {
                    fail(format!(
                        "{} signed-out forms got no post from the scan: security/zap.yaml's requestor (target/security/server.log)",
                        seen.unreached
                    ));
                }
                (seen.broke.to_string(), seen.unreached.to_string())
            }
            None => {
                fail("the site's log could not be read: target/security/server.log".to_owned());
                ("?".to_owned(), "?".to_owned())
            }
        };

        let refused_before = refusals_logged(&server_log);
        let posted = forged_posts(&own, scan.forged);
        if posted.wrong > 0 {
            fail(format!(
                "{} forged posts got another answer than they must",
                posted.wrong
            ));
        }
        let mut logged = 0;
        for _ in 0..5 {
            logged = refusals_logged(&server_log).saturating_sub(refused_before);
            if logged >= posted.refusals {
                break;
            }
            thread::sleep(Duration::from_millis(200));
        }
        if logged != posted.refusals {
            fail(format!(
                "the site's log has {logged} refusals of {} (target/security/server.log)",
                posted.refusals
            ));
        }

        if scan.probes {
            let mut probes = steps::command(root.join("security/probes.sh"));
            probes.current_dir(root).env("SCAN_SITE", &own);
            match steps::run(&mut probes, None)? {
                Outcome::Stopped => return Ok(130),
                Outcome::Exited(status) if status.success() => {}
                outcome => fail(format!(
                    "security/probes.sh failed (exit {})",
                    outcome.code()
                )),
            }
        }

        // A stop during the checks is a stop, never a verdict.
        if steps::stopped() {
            return Ok(130);
        }
        self.said = true;
        log::line(
            self.settings,
            &self.hash,
            &self.branch,
            "scan",
            log::mac_of(),
            Verdict::of(!failed).as_str(),
            &format!(
                "ZAP failing alerts {alarms}{attacked}{session}, Nuclei lost the site on {lost} requests, 5xx {broke}, forms with no post {unreached}, forged posts {}/{} as expected (target/security/)",
                posted.as_expected, posted.sent
            ),
        )?;
        Ok(u8::from(failed))
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        removed(&self.boxes);
        if let Some(mut site) = self.site.take() {
            // Its group TERMed, then KILLed after the grace.
            let _ = steps::stop(&mut site);
        }
        if let Ok(mut left) = LEFT.lock() {
            *left = None;
        }
        if !self.said {
            let _ = log::line(
                self.settings,
                &self.hash,
                &self.branch,
                "scan",
                log::mac_of(),
                Verdict::Red.as_str(),
                &format!("did not finish, exit {} (target/security/)", self.code),
            );
        }
    }
}

/// A scanner run in its container, its output in `out`: its exit code;
/// `None` where it was stopped, its container sent first the INT Nuclei
/// stops cleanly on, then its client the step's TERM and KILL.
fn scanned(command: &mut Command, out: &Path, name: &str) -> Result<Option<u8>> {
    let file = File::create(out).with_context(|| format!("{} not made", out.display()))?;
    let errors = file.try_clone().context("the output not shared")?;
    let interrupt = |_| {
        let _ = steps::command("docker")
            .args(["kill", "--signal", "INT", name])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    };
    let outcome = steps::run_with(
        command.stdout(file).stderr(errors),
        None,
        Some((&interrupt, steps::GRACE)),
    )?;
    Ok(match outcome {
        Outcome::Stopped => None,
        outcome => Some(outcome.code()),
    })
}

/// The containers gone, wherever they are.
fn removed(boxes: &[String]) {
    let _ = steps::command("docker")
        .args(["rm", "-f"])
        .args(boxes)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// The site's answer to a request of `args` to `url`: its status, `000`
/// where it gave none in 10 s.
pub fn answer(args: &[&str], url: &str) -> String {
    let mut asked = vec!["-o", "/dev/null", "-w", "%{http_code}"];
    asked.extend(args);
    asked.push(url);
    status_of(steps::curl(&asked, None))
}

/// The status curl printed, `000` where it printed none.
fn status_of(said: std::io::Result<(bool, String)>) -> String {
    said.ok()
        .map(|(_, out)| out.trim().to_owned())
        .filter(|code| !code.is_empty())
        .unwrap_or_else(|| "000".to_owned())
}

/// Whether the session's cookie, kept off the process list, opens the
/// signed-in page.
fn signed_in(own: &str, page: &str, cookie: &str) -> bool {
    let config = format!(
        "header = {}\nurl = {}\n",
        sign_in::quoted(&format!("Cookie: {cookie}")),
        sign_in::quoted(&format!("{own}{page}"))
    );
    status_of(steps::curl(
        &["-o", "/dev/null", "-w", "%{http_code}"],
        Some(&config),
    )) == "200"
}

/// The rules of ZAP's plan the verdict reads, its `outputSummary` job's.
#[derive(Debug, PartialEq)]
struct ZapRules {
    fail: Vec<u32>,
    ignore: Vec<u32>,
}

/// The plan's rules, each a line `- {id: N, action: FAIL|IGNORE}`; else why
/// not, a line in that start (`- {id:`, spaces anywhere between) it cannot
/// read or no rule at all, so none is left out unsaid.
fn zap_rules(plan: &str) -> Result<ZapRules, String> {
    let mut rules = ZapRules {
        fail: Vec::new(),
        ignore: Vec::new(),
    };
    for (number, line) in plan.lines().enumerate() {
        let rest = line
            .trim_start()
            .strip_prefix('-')
            .and_then(|rest| rest.trim_start().strip_prefix('{'))
            .and_then(|rest| rest.trim_start().strip_prefix("id:"));
        let unread = || {
            format!(
                "security/zap.yaml:{}: a rule not read as {{id: N, action: FAIL|IGNORE}}",
                number + 1
            )
        };
        let Some(rest) = rest else {
            // An action in another form (a block, the keys turned round).
            let code = line.split('#').next().unwrap_or_default();
            if code.contains("action:") && (code.contains("FAIL") || code.contains("IGNORE")) {
                return Err(unread());
            }
            continue;
        };
        let (inside, after) = rest.split_once('}').ok_or_else(unread)?;
        let after = after.trim();
        if !(after.is_empty() || after.starts_with('#')) {
            return Err(unread());
        }
        let (id, action) = inside.split_once(',').ok_or_else(unread)?;
        let id = id.trim().parse::<u32>().map_err(|_| unread())?;
        match action.trim().strip_prefix("action:").map(str::trim) {
            Some("FAIL") => rules.fail.push(id),
            Some("IGNORE") => rules.ignore.push(id),
            _ => return Err(unread()),
        }
    }
    if rules.fail.is_empty() && rules.ignore.is_empty() {
        return Err(
            "security/zap.yaml has no rules (`- {id: N, action: FAIL|IGNORE}` lines)".to_owned(),
        );
    }
    Ok(rules)
}

/// Each attack of ZAP's plan (an `activeScan` job), in its order: its time
/// limit in seconds, `None` where it sets none.
fn attack_limits(plan: &str) -> Vec<Option<f64>> {
    let mut limits = Vec::new();
    let mut inside = false;
    for line in plan.lines() {
        let code = line.split('#').next().unwrap_or_default().trim();
        let code = code.trim_start_matches("- ").trim_start();
        if let Some(kind) = code.strip_prefix("type:") {
            inside = kind.trim().trim_matches(['"', '\'']) == "activeScan";
            if inside {
                limits.push(None);
            }
        } else if inside
            && let Some(minutes) = code.strip_prefix("maxScanDurationInMins:")
            && let Some(limit) = limits.last_mut()
        {
            // 0 is ZAP's word for none.
            *limit = minutes
                .trim()
                .trim_matches(['"', '\''])
                .parse::<f64>()
                .ok()
                .filter(|minutes| *minutes > 0.0)
                .map(|minutes| minutes * 60.0);
        }
    }
    limits
}

/// What ZAP's log says of the plan's attacks.
#[derive(Debug, Default, PartialEq)]
struct Attacks {
    /// Each attack that never ran, broke or was cut, and how.
    undone: Vec<String>,
    /// Each rule cut at its own time limit, the attack going on without it.
    short: Vec<String>,
}

/// One attack in ZAP's log.
struct Attack<'a> {
    id: &'a str,
    /// The rules it started.
    rules: usize,
    /// Whether a rule was stopped with it.
    stopped: bool,
    /// How long it took, once it ended.
    seconds: Option<f64>,
}

/// The plan's attacks as ZAP's log tells them. One past its limit ends as
/// completed too, the rules it never started named nowhere: the rule it
/// stopped tells, or, between two rules, its time alone (ZAP 2.17.1,
/// `HostProcess`).
fn attacks(log: &str, limits: &[Option<f64>]) -> Attacks {
    let mut seen: Vec<Attack> = Vec::new();
    let mut attacks = Attacks::default();
    for line in log.lines() {
        if line.contains(" - An error occurred while active scanning") {
            attacks.undone.push("one broke on an error".to_owned());
        } else if let Some((_, said)) = line.split_once(" Scanner - scanner with ID ") {
            let (id, said) = said.split_once(' ').unwrap_or_default();
            if said == "started" {
                seen.push(Attack {
                    id,
                    rules: 0,
                    stopped: false,
                    seconds: None,
                });
            } else if let Some(took) = said.strip_prefix("completed in ")
                && let Some(attack) = seen.iter_mut().find(|attack| attack.id == id)
            {
                attack.seconds = took.trim_end_matches(['s', '.']).parse().ok();
            }
        } else if let Some((_, said)) = line.split_once(" HostProcess - ") {
            if said.starts_with("start host ") {
                if let Some(attack) = seen.last_mut() {
                    attack.rules += 1;
                }
            } else if said.starts_with("stopped host/plugin ") {
                if let Some(attack) = seen.last_mut() {
                    attack.stopped = true;
                }
            } else if let Some(rule) = said.strip_prefix("skipped plugin [exceeded max rule time] ")
            {
                let rule = rule.split(" and ").next().unwrap_or_default();
                attacks.short.push(rule.to_owned());
            }
        }
    }
    for at in 0..limits.len().max(seen.len()) {
        let limit = limits.get(at).copied().flatten().unwrap_or(f64::INFINITY);
        let how = match seen.get(at) {
            None => "never ran".to_owned(),
            Some(Attack {
                seconds: None,
                rules,
                ..
            }) => format!("did not end, {rules} rules started"),
            Some(Attack {
                seconds: Some(took),
                rules,
                stopped,
                ..
            }) if *stopped || *took > limit => format!(
                "was cut after {:.0} minutes, {rules} rules started (fewer pages by its context's dataDrivenNodes, or a longer maxScanDurationInMins)",
                took / 60.0
            ),
            Some(Attack { rules: 0, .. }) => "started no rule".to_owned(),
            Some(_) => continue,
        };
        attacks.undone.push(format!("attack {} {how}", at + 1));
    }
    attacks
}

/// ZAP's alerts printed, the plan's ignored and its false positives
/// (confidence 0) left out: how many fail the scan, a High or a rule the
/// plan fails; `None` where the report is no JSON.
fn zap_alarms(report: &str, rules: &ZapRules) -> Option<usize> {
    let report = serde_json::from_str::<Value>(report).ok()?;
    let mut alarms = 0;
    // No site list, no report ZAP's traditional-json wrote: unread, not clean.
    for site in report["site"].as_array()? {
        for alert in site["alerts"].as_array().into_iter().flatten() {
            let rule = text(&alert["pluginid"]);
            let risk = text(&alert["riskcode"]);
            let number = rule.parse::<u32>().ok();
            if number.is_some_and(|rule| rules.ignore.contains(&rule))
                || text(&alert["confidence"]) == "0"
            {
                continue;
            }
            let fails = number.is_some_and(|rule| rules.fail.contains(&rule)) || risk == "3";
            alarms += usize::from(fails);
            let name = match risk.as_str() {
                "0" => "Informational",
                "1" => "Low",
                "2" => "Medium",
                "3" => "High",
                _ => "?",
            };
            eprintln!(
                "   {name}: {} [{rule}] ({}){}",
                text(&alert["name"]),
                text(&alert["count"]),
                if fails { " FAILS THE SCAN" } else { "" }
            );
        }
    }
    Some(alarms)
}

/// Nuclei's findings on our site printed (some templates probe the Mac's
/// other ports, where another project's site may answer): how many its
/// report holds, ours or not; `None` where a line is no JSON.
fn nuclei_findings(found: &str, port: u16) -> Option<usize> {
    let (ours, elsewhere) = nuclei_split(found, port)?;
    println!(
        "Nuclei's findings on the site (target/security/nuclei.jsonl): {} ({elsewhere} on other ports, not ours)",
        ours.len()
    );
    for line in &ours {
        println!("{line}");
    }
    Some(ours.len() + elsewhere)
}

/// Whether a place names the port: `:<port>` with no digit after it, so
/// 3128 is never read in 31280.
fn names_port(place: &str, port: u16) -> bool {
    let colon = format!(":{port}");
    place
        .match_indices(&colon)
        .any(|(at, _)| !place[at + colon.len()..].starts_with(|next: char| next.is_ascii_digit()))
}

/// Nuclei's findings split by port: the site's own, each as printed, and
/// how many were on other ports; `None` where a line is no JSON.
fn nuclei_split(found: &str, port: u16) -> Option<(Vec<String>, usize)> {
    let mut ours = Vec::new();
    let mut elsewhere = 0;
    for line in found.lines().filter(|line| !line.trim().is_empty()) {
        let finding = serde_json::from_str::<Value>(line).ok()?;
        let at = text(&finding["matched-at"]);
        if names_port(&at, port) || text(&finding["port"]) == port.to_string() {
            ours.push(format!(
                "   {}: {} {at}",
                text(&finding["info"]["severity"]),
                text(&finding["template-id"])
            ));
        } else {
            elsewhere += 1;
        }
    }
    Some((ours, elsewhere))
}

/// The matches Nuclei's own summary counts (`… 6 matches found.`); `None`
/// where it gives no count.
fn matches_found(out: &str) -> Option<usize> {
    out.lines().rev().find_map(|line| {
        let before = line.strip_suffix(" matches found.")?;
        before.rsplit(' ').next()?.parse().ok()
    })
}

/// The requests Nuclei lost to the network on our site's port, the
/// templates that time out by design and the TLS checks against the plain
/// http port left out, each template printed;
/// `None` where a line is no JSON.
fn lost_requests(errors: &str, port: u16) -> Option<usize> {
    let mut lost = Vec::new();
    for line in errors.lines().filter(|line| !line.trim().is_empty()) {
        let error = serde_json::from_str::<Value>(line).ok()?;
        let template = text(&error["template"]);
        let place = format!("{} {}", text(&error["address"]), text(&error["input"]));
        if !names_port(&place, port)
            || error["type"] == "ssl"
            || BY_DESIGN.iter().any(|name| template.ends_with(name))
        {
            continue;
        }
        let said = text(&error["error"]);
        if NETWORK.iter().any(|word| said.contains(word)) {
            lost.push(template.rsplit('/').next().unwrap_or_default().to_owned());
        }
    }
    eprintln!(
        "Nuclei lost the site on {} requests (target/security/nuclei-errors.jsonl)",
        lost.len()
    );
    let named: BTreeSet<_> = lost.iter().collect();
    for template in named {
        eprintln!("   {template}");
    }
    Some(lost.len())
}

/// What the site's log says the scanners reached.
struct Reached {
    /// Requests answered with a 5xx.
    broke: usize,
    /// Forms no post reached.
    unreached: usize,
}

/// The site's line a request read: the routes that answered (never a
/// miss's 404 or 405, nor a file), each 5xx, and the forms' posts from
/// line `scan_from` on, in every language, each printed.
fn reached(log: &str, scan_from: usize, scan: &Scan) -> Reached {
    let path_key = format!("{}=", scan.path_field);
    let mut routes = BTreeSet::new();
    let mut broke = Vec::new();
    let mut refused = 0;
    let mut forms: Vec<(&str, usize, usize)> =
        scan.forms.iter().map(|form| (*form, 0, 0)).collect();
    for (number, raw) in log.lines().enumerate() {
        let plain = without_colours(raw);
        if !plain.contains("finished processing request") {
            continue;
        }
        let field = |key: &str| {
            plain
                .split_whitespace()
                .find_map(|word| word.strip_prefix(key))
                .map(str::to_owned)
        };
        let (Some(status), Some(method), Some(uri)) =
            (field("status="), field("http.method="), field(&path_key))
        else {
            continue;
        };
        let path = uri.split('?').next().unwrap_or_default();
        refused += usize::from(status == "429");
        if method == "POST" && number >= scan_from {
            let form_path = without_language(path, scan.languages);
            if let Some(form) = forms.iter_mut().find(|(form, _, _)| *form == form_path) {
                form.1 += 1;
                form.2 += usize::from(status == "429");
            }
        }
        let folder = path
            .trim_start_matches('/')
            .split('/')
            .next()
            .unwrap_or_default();
        if status.starts_with('5') {
            broke.push(format!(
                "{status} {method} {}",
                uri.chars().take(120).collect::<String>()
            ));
        } else if status != "404" && status != "405" && !scan.file_folders.contains(&folder) {
            routes.insert(format!("{method} {path}"));
        }
    }
    eprintln!(
        "The routes that answered the scan: {} (target/security/server.log); {refused} requests refused by a bucket (429)",
        routes.len()
    );
    for route in &routes {
        eprintln!("   {route}");
    }
    for each in &broke {
        eprintln!("   broke: {each}");
    }
    eprintln!("The signed-out forms posted by the scan (refused by a bucket):");
    for (form, posts, refusals) in &forms {
        eprintln!("   {form} {posts} ({refusals})");
    }
    Reached {
        broke: broke.len(),
        unreached: forms.iter().filter(|(_, posts, _)| *posts == 0).count(),
    }
}

/// A path without its language's first folder (`/hr/contact` is `/contact`).
fn without_language<'a>(path: &'a str, languages: &[&str]) -> &'a str {
    languages
        .iter()
        .find_map(|language| {
            path.strip_prefix('/')?
                .strip_prefix(language)
                .filter(|rest| rest.starts_with('/'))
        })
        .unwrap_or(path)
}

/// A log line without its terminal colours.
fn without_colours(line: &str) -> String {
    let mut plain = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for end in chars.by_ref() {
                if end == 'm' {
                    break;
                }
            }
        } else {
            plain.push(c);
        }
    }
    plain
}

/// How many cross-site posts the site's log says it refused.
fn refusals_logged(server_log: &Path) -> usize {
    text_of(server_log).map_or(0, |log| log.matches(REFUSED_LINE).count())
}

/// What our forged posts got.
struct Posted {
    /// Those answered as they must be.
    as_expected: usize,
    /// Those sent.
    sent: usize,
    /// Those meant to be refused.
    refusals: usize,
    /// Those answered otherwise, each said.
    wrong: usize,
}

/// What a forged post should meet.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Want {
    Refused,
    Passed,
}

impl fmt::Display for Want {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Refused => "refused",
            Self::Passed => "passed",
        })
    }
}

/// Our own forged posts to each target, which neither scanner sends: three
/// from another site refused (403), two from our own page let through to
/// the target's own answer; each held to 10 s, each said as it is answered.
fn forged_posts(own: &str, targets: &[Forged]) -> Posted {
    let origin = format!("Origin: {own}");
    let posts: [(Want, &str, &[&str]); 5] = [
        (
            Want::Refused,
            "an old browser's from another site, by its Origin",
            &["-H", "Origin: https://another.example"],
        ),
        (
            Want::Refused,
            "a browser's from another site",
            &[
                "-H",
                "Sec-Fetch-Site: cross-site",
                "-H",
                "Origin: https://another.example",
            ],
        ),
        (
            Want::Refused,
            "a browser's from a sibling subdomain",
            &["-H", "Sec-Fetch-Site: same-site"],
        ),
        (
            Want::Passed,
            "an old browser's from our own page, by its Origin",
            &["-H", &origin],
        ),
        (
            Want::Passed,
            "a browser's from our own page",
            &["-H", "Sec-Fetch-Site: same-origin", "-H", &origin],
        ),
    ];
    let mut posted = Posted {
        as_expected: 0,
        sent: 0,
        refusals: 0,
        wrong: 0,
    };
    let mut last_refused: Option<Instant> = None;
    for target in targets {
        println!("Our forged posts to {}:", target.path);
        for &(want, what, headers) in &posts {
            if want == Want::Refused {
                if let Some(wait) =
                    last_refused.and_then(|at| REFUSAL_GAP.checked_sub(at.elapsed()))
                {
                    thread::sleep(wait);
                }
                last_refused = Some(Instant::now());
            }
            let mut args = vec!["-X", "POST", "-d", ""];
            args.extend_from_slice(headers);
            let got = answer(&args, &format!("{own}{}", target.path));
            posted.sent += 1;
            let expected = if want == Want::Refused {
                posted.refusals += 1;
                "403".to_owned()
            } else {
                target.passed.to_string()
            };
            if got == expected {
                posted.as_expected += 1;
                println!("   {want}: {}, {what} ({got})", target.path);
            } else if got == "000" {
                posted.wrong += 1;
                eprintln!(
                    "   not {want}: {}, {what} (no answer within 10 s: the site down? target/security/server.log)",
                    target.path
                );
            } else {
                posted.wrong += 1;
                eprintln!("   not {want}: {}, {what} ({got})", target.path);
            }
        }
    }
    posted
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCAN: Scan = Scan {
        port: 3128,
        mail: (1149, 8149),
        raised: &[],
        path_field: "http.uri",
        file_folders: &["pkg", "js"],
        forms: &["/contact", "/login"],
        languages: &["hr", "en"],
        forged: &[],
        sign_in: None,
        probes: false,
    };

    /// governor holds a bucket's refill times its size as nanoseconds in a
    /// u64, and a debug build panics past it.
    #[test]
    fn a_raised_bucket_refilled_every_half_hour_fits_the_limiters_clock() {
        let half_hour: u64 = 30 * 60 * 1_000_000_000;
        let raised: u64 = RAISED.parse().expect("a number");
        assert!(half_hour.checked_mul(raised).is_some(), "{RAISED}");
    }

    #[test]
    fn zap_rules_are_the_plans_and_a_rule_not_read_refuses_the_scan() {
        let plan = "jobs:\n  - type: outputSummary\n    rules:\n      # what fails\n      - {id: 10020, action: FAIL} # Anti-clickjacking\n      - {id: 10096,  action: IGNORE}\n      -  { id: 10021, action: FAIL }\n";
        assert_eq!(
            zap_rules(plan),
            Ok(ZapRules {
                fail: vec![10020, 10021],
                ignore: vec![10096],
            })
        );
        for bad in [
            "      - {id: 10020, action: WARN}",
            "      - {id: ten, action: FAIL}",
            "      - {id: 10020}",
            "      - {id: 10020, action: FAIL",
            "      - {id: 10020, action: FAIL} extra",
            "      - {action: FAIL, id: 10020}",
            "        action: IGNORE",
        ] {
            assert_eq!(
                zap_rules(&format!("rules:\n{bad}\n")),
                Err(
                    "security/zap.yaml:2: a rule not read as {id: N, action: FAIL|IGNORE}"
                        .to_owned()
                ),
                "{bad}"
            );
        }
        assert!(zap_rules("jobs:\n  - type: spider\n").is_err());
        // A policy's own rules in block style are no FAIL or IGNORE line.
        assert!(
            zap_rules("policyDefinition:\n  rules:\n    - id: 40026\n      strength: high\n      - {id: 10020, action: FAIL}\n")
                .is_ok()
        );
    }

    #[test]
    fn zap_fails_on_a_high_or_a_failed_rule_never_an_ignored_one_or_a_false_positive() {
        let rules = ZapRules {
            fail: vec![10020],
            ignore: vec![10096],
        };
        let report = r#"{"site":[{"alerts":[
            {"pluginid":"10020","riskcode":"1","confidence":"2","name":"a","count":"1"},
            {"pluginid":"40012","riskcode":"3","confidence":"2","name":"b","count":"1"},
            {"pluginid":"40013","riskcode":"3","confidence":"0","name":"c","count":"1"},
            {"pluginid":"10096","riskcode":"3","confidence":"3","name":"d","count":"1"},
            {"pluginid":"10021","riskcode":"2","confidence":"2","name":"e","count":"1"}]}]}"#;
        assert_eq!(zap_alarms(report, &rules), Some(2));
        assert_eq!(zap_alarms("not json", &rules), None);
        for unread in ["{}", "[]", "null", r#"{"site":{}}"#] {
            assert_eq!(zap_alarms(unread, &rules), None, "{unread}");
        }
    }

    #[test]
    fn attack_limits_are_the_plans_activescans_alone() {
        let plan = "jobs:\n  - type: activeScan-config\n    parameters:\n      maxScanDurationInMins: 9\n  - type: activeScan # signed out\n    parameters:\n      maxScanDurationInMins: 15 # minutes\n  - type: spider\n    parameters:\n      maxDuration: 3\n  # - type: activeScan\n  - name: signed in\n    type: \"activeScan\"\n    parameters:\n      context: site\n  - type: activeScan\n    parameters:\n      maxScanDurationInMins: 0\n  - type: activeScan\n    parameters:\n      maxScanDurationInMins: \"30\"\n";
        assert_eq!(attack_limits(plan), [Some(900.0), None, None, Some(1800.0)]);
        assert!(attack_limits("jobs:\n  - type: spider\n").is_empty());
    }

    /// ZAP's own lines (the scan of 2026-12-25): the first attack whole, the
    /// second cut at its half hour, its rules after the eighth named nowhere.
    #[test]
    fn an_attack_cut_by_its_limit_is_told_from_a_whole_one_and_a_rule_cut_alone() {
        let first = "2026-12-25 14:39:54,449 [main ] INFO  Scanner - scanner with ID 0 started\n\
            2026-12-25 14:39:54,468 [ZAP-Scanner-0] INFO  HostProcess - start host http://visitor.internal:3128 | PathTraversalScanRule strength MEDIUM threshold MEDIUM\n\
            2026-12-25 14:39:57,301 [ZAP-Scanner-0] INFO  HostProcess - completed host/plugin http://visitor.internal:3128 | PathTraversalScanRule in 2.833s with 486 message(s) sent and 0 alert(s) raised.\n\
            2026-12-25 14:43:57,487 [ZAP-Scanner-0] INFO  HostProcess - skipped plugin [no Active Scan OAST service is selected] http://visitor.internal:3128 | Log4ShellScanRule in 0.001s with 0 message(s) sent and 0 alert(s) raised.\n\
            2026-12-25 14:44:20,335 [ZAP-Scanner-0] INFO  HostProcess - completed host http://visitor.internal:3128 in 265.881s with 183 alert(s) raised.\n\
            2026-12-25 14:44:20,335 [Thread-4] INFO  Scanner - scanner with ID 0 completed in 265.886s\n";
        let second = "2026-12-25 14:50:32,067 [main ] INFO  Scanner - scanner with ID 1 started\n\
            2026-12-25 14:50:34,780 [ZAP-Scanner-0] INFO  HostProcess - start host http://host.docker.internal:3128 | PathTraversalScanRule strength MEDIUM threshold MEDIUM\n\
            2026-12-25 14:55:34,829 [ZAP-Scanner-0] INFO  HostProcess - skipped plugin [exceeded max rule time] http://host.docker.internal:3128 | PathTraversalScanRule in 300.047s with 58673 message(s) sent and 0 alert(s) raised.\n\
            2026-12-25 15:15:35,141 [ZAP-Scanner-0] INFO  HostProcess - start host http://host.docker.internal:3128 | ExternalRedirectScanRule strength MEDIUM threshold MEDIUM\n\
            2026-12-25 15:20:32,136 [ZAP-Scanner-0] INFO  HostProcess - stopped host/plugin http://host.docker.internal:3128 | ExternalRedirectScanRule in 296.993s with 101781 message(s) sent and 0 alert(s) raised.\n\
            2026-12-25 15:20:32,138 [Thread-803] INFO  Scanner - scanner with ID 1 completed in 1800.071s\n";
        let both = format!("{first}{second}");
        let short = [
            "http://host.docker.internal:3128 | PathTraversalScanRule in 300.047s with 58673 message(s) sent",
        ];
        let cut = [
            "attack 2 was cut after 30 minutes, 2 rules started (fewer pages by its context's dataDrivenNodes, or a longer maxScanDurationInMins)",
        ];
        // By the rule stopped with it, whatever was read of its limit.
        for limits in [&[Some(900.0), Some(1800.0)][..], &[None, None], &[None]] {
            let seen = attacks(&both, limits);
            assert_eq!(seen.undone, cut);
            assert_eq!(seen.short, short);
        }
        // Between two rules none is stopped: by its time, and whole under a
        // longer limit, the rule cut alone still said.
        let between = both.replace("stopped host/plugin", "completed host/plugin");
        assert_eq!(attacks(&between, &[None, Some(1800.0)]).undone, cut);
        let whole = attacks(&between, &[Some(900.0), Some(3600.0)]);
        assert!(whole.undone.is_empty(), "{:?}", whole.undone);
        assert_eq!(whole.short, short);

        let undone = |log: &str| attacks(log, &[None]).undone;
        assert_eq!(undone(""), ["attack 1 never ran"]);
        let started = "x [main ] INFO  Scanner - scanner with ID 0 started\n";
        assert_eq!(undone(started), ["attack 1 did not end, 0 rules started"]);
        assert_eq!(
            undone(&format!(
                "{started}x INFO  Scanner - scanner with ID 0 completed in 0.1s\n"
            )),
            ["attack 1 started no rule"]
        );
        assert_eq!(
            undone(&format!(
                "{first}x ERROR HostProcess - An error occurred while active scanning:\n"
            )),
            ["one broke on an error"]
        );
        assert_eq!(attacks(first, &[None; 2]).undone, ["attack 2 never ran"]);
    }

    #[test]
    fn lost_requests_count_our_port_and_network_errors_alone() {
        let errors = [
            r#"{"template":"http/a.yaml","address":"host.docker.internal:3128","input":"x","error":"i/o timeout"}"#,
            r#"{"template":"http/a.yaml","address":"host.docker.internal:3128","input":"x","error":"EOF"}"#,
            r#"{"template":"http/b.yaml","address":"host.docker.internal:8080","input":"x","error":"i/o timeout"}"#,
            r#"{"template":"http/b.yaml","address":"host.docker.internal:31280","input":"x","error":"i/o timeout"}"#,
            r#"{"template":"http/cves/2019/CVE-2019-12987.yaml","address":"host.docker.internal:3128","input":"x","error":"i/o timeout"}"#,
            r#"{"template":"http/c.yaml","address":"host.docker.internal:3128","input":"x","error":"template syntax"}"#,
            r#"{"template":"/templates/http/honeypot/dionaea-http-honeypot-detect.yaml","type":"http","address":"host.docker.internal:3128","input":"x","error":"cause=\"i/o timeout\""}"#,
            r#"{"template":"/templates/http/vulnerabilities/other/processmaker-lfi.yaml","type":"http","address":"host.docker.internal:3128","input":"x","error":"cause=\"i/o timeout\""}"#,
            r#"{"template":"cisco-ios-xe-panel","type":"ssl","address":"host.docker.internal:3128","input":"host.docker.internal:3128","error":"cause=\"could not connect to host\""}"#,
            r#"{"template":"http/d.yaml","type":"http","address":"host.docker.internal:3128","input":"x","error":"port closed or filtered","kind":"network-permanent-error"}"#,
            r#"{"template":"http/d.yaml","type":"http","address":"host.docker.internal:4040","input":"x","error":"port closed or filtered","kind":"network-permanent-error"}"#,
            "",
        ]
        .join("\n");
        assert_eq!(lost_requests(&errors, 3128), Some(3));
        assert_eq!(lost_requests("{\"template\":", 3128), None);
    }

    #[test]
    fn nuclei_counts_every_finding_and_its_summary() {
        let found = [
            r#"{"template-id":"a","matched-at":"http://host.docker.internal:3128/x","info":{"severity":"low"}}"#,
            r#"{"template-id":"b","matched-at":"http://host.docker.internal:8080/","port":"8080","info":{"severity":"info"}}"#,
        ]
        .join("\n");
        assert_eq!(nuclei_findings(&found, 3128), Some(2));
        assert_eq!(nuclei_findings("{cut", 3128), None);
        // The site's own by its address or its port field; another port's not.
        let by_port = [
            r#"{"template-id":"c","matched-at":"host.docker.internal","port":"3128","info":{"severity":"medium"}}"#,
            r#"{"template-id":"d","matched-at":"http://host.docker.internal:31280/","info":{"severity":"high"}}"#,
        ]
        .join("\n");
        assert_eq!(
            nuclei_split(&format!("{found}\n{by_port}"), 3128),
            Some((
                vec![
                    "   low: a http://host.docker.internal:3128/x".to_owned(),
                    "   medium: c host.docker.internal".to_owned(),
                ],
                2
            ))
        );
        assert_eq!(
            matches_found("[INF] Templates loaded\n[INF] Scan completed in 1m. 6 matches found.\n"),
            Some(6)
        );
        assert_eq!(matches_found("[INF] No results found."), None);
    }

    #[test]
    fn the_log_counts_5xx_and_form_posts_from_the_scans_start_in_every_language() {
        let log = [
            "finished processing request status=200 http.method=POST http.uri=/contact",
            "finished processing request status=429 http.method=POST http.uri=/en/login?next=/",
            "\u{1b}[2mfinished processing request\u{1b}[0m latency=1 status=500 x=1 http.method=GET http.uri=/boom?q=1",
            "finished processing request status=200 http.method=GET http.uri=/pkg/site.js",
            "something else",
        ]
        .join("\n");
        let seen = reached(&log, 1, &SCAN);
        assert_eq!(seen.broke, 1);
        assert_eq!(
            seen.unreached, 1,
            "the contact's post came before the scan, the login's in English after it"
        );
        assert_eq!(without_language("/hr/contact", SCAN.languages), "/contact");
        assert_eq!(
            without_language("/hrvatska/contact", SCAN.languages),
            "/hrvatska/contact"
        );
        assert_eq!(without_language("/en", SCAN.languages), "/en");
    }
}
