//! `probe`: a running site's hand checks, each a line, by curl:
//!
//!   probe statuses <base> <path>[=<status>]…   each path's status (200
//!                    unless given), type, size and time; no `x-powered-by`
//!   probe headers <url>     the security headers there, and the CSP's
//!                    nonce new on a second request
//!   probe burst <url> <n> [--ip <address>]   n requests, their statuses
//!                    counted; `{i}` in the address numbers each request
//!   probe redirects <host>  http and www to https://<host>/, the first hop
//!                    a 301
//!   probe sigterm [<port>]  the debug server started (on the release
//!                    try's port), sent a TERM once it listens: exit 0
//!
//! Exits 1 where a check misses, 2 on a wrong call, 130 stopped.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    os::unix::process::CommandExt,
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process};

use crate::{Settings, git, release, site, steps, words};

const USAGE: &str = "usage: cargo xtask probe statuses <base> <path>[=<status>]… | headers <url> | burst <url> <n> [--ip <address>] | redirects <host> | sigterm [<port>]";

/// The security headers every page carries, by the start of their names.
const SECURITY: [&str; 7] = [
    "content-security-policy",
    "x-frame-options",
    "referrer-policy",
    "permissions-policy",
    "cross-origin-",
    "strict-transport-security",
    "x-content-type-options",
];

/// The word: 0 every check held, 1 where one missed, 2 on a wrong call.
pub fn word(settings: &Settings, rest: &[OsString]) -> u8 {
    let words: Vec<&str> = rest.iter().filter_map(|word| word.to_str()).collect();
    let checked = match words.as_slice() {
        ["statuses", base, paths @ ..] if !paths.is_empty() => statuses(base, paths),
        ["headers", url] => headers(url),
        ["burst", url, n] => n
            .parse()
            .map_or_else(|_| Err(Ended::Wrong), |n| burst(url, n, None)),
        ["burst", url, n, "--ip", ip] => n
            .parse()
            .map_or_else(|_| Err(Ended::Wrong), |n| burst(url, n, Some(ip))),
        ["redirects", host] => redirects(host),
        ["sigterm"] => sigterm(settings, None),
        ["sigterm", port] => port
            .parse()
            .map_or_else(|_| Err(Ended::Wrong), |port| sigterm(settings, Some(port))),
        _ => Err(Ended::Wrong),
    };
    match checked {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(Ended::Wrong) => {
            eprintln!("{USAGE}");
            2
        }
        Err(Ended::Stopped) => 130,
    }
}

/// Why a check ended without its verdict.
enum Ended {
    /// A wrong call.
    Wrong,
    /// A TERM, an INT or a HUP.
    Stopped,
}

/// A check's line, `ok` or `MISS` before it: whether it held.
fn said(ok: bool, what: &str) -> bool {
    println!("{} {what}", if ok { "ok  " } else { "MISS" });
    ok
}

/// curl's output for `args` (shared CI's curl: quiet, 10 s), whether it
/// succeeded or not; empty where it did not start. A stop meanwhile is the
/// check's end, never a miss.
fn curl(args: &[String]) -> Result<String, Ended> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let answer = steps::curl(&args, None).map_or_else(|_| String::new(), |(_, out)| out);
    if steps::stopped() {
        Err(Ended::Stopped)
    } else {
        Ok(answer)
    }
}

/// Each path's status against its expected one, and no `x-powered-by`.
fn statuses(base: &str, paths: &[&str]) -> Result<bool, Ended> {
    let base = base.trim_end_matches('/');
    let mut all = true;
    for given in paths {
        let (path, wanted) = wanted_of(given);
        let format =
            "%{http_code}\t%{content_type}\t%{size_download}\t%{time_total}\t%header{x-powered-by}";
        let answer = curl(&[
            "-o".into(),
            "/dev/null".into(),
            "-w".into(),
            format.into(),
            format!("{base}{path}"),
        ])?;
        let fields: Vec<&str> = answer.split('\t').collect();
        let status: u16 = fields
            .first()
            .and_then(|code| code.parse().ok())
            .unwrap_or(0);
        let powered = fields.get(4).is_some_and(|value| !value.trim().is_empty());
        let ok = status == wanted && !powered;
        all &= said(
            ok,
            &format!(
                "{path:<40} {status} (wanted {wanted}) {} {}B {}s{}",
                fields
                    .get(1)
                    .copied()
                    .filter(|kind| !kind.is_empty())
                    .unwrap_or("-"),
                fields.get(2).copied().unwrap_or("0"),
                fields.get(3).copied().unwrap_or("0"),
                if powered { ", x-powered-by sent" } else { "" }
            ),
        );
    }
    Ok(all)
}

/// A path and the status it should answer: `=` and three digits at its
/// end, else 200, so a query's `=` stays the path's.
fn wanted_of(given: &str) -> (&str, u16) {
    given
        .rsplit_once('=')
        .filter(|(_, status)| status.len() == 3)
        .and_then(|(path, status)| Some((path, status.parse().ok()?)))
        .unwrap_or((given, 200))
}

/// The answer's headers, names lowercased, from `curl -D -` of a GET.
fn headers_of(url: &str) -> Result<Vec<(String, String)>, Ended> {
    let answer = curl(&[
        "-o".into(),
        "/dev/null".into(),
        "-D".into(),
        "-".into(),
        url.into(),
    ])?;
    Ok(answer
        .lines()
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            Some((name.trim().to_lowercase(), value.trim().to_owned()))
        })
        .collect())
}

/// The CSP's nonce, where it has one.
fn nonce(headers: &[(String, String)]) -> Option<String> {
    let csp = headers
        .iter()
        .find(|(name, _)| name == "content-security-policy")?;
    let start = csp.1.find("'nonce-")? + "'nonce-".len();
    let rest = &csp.1[start..];
    Some(rest[..rest.find('\'')?].to_owned())
}

/// Each security header there, and a nonce new on a second request.
fn headers(url: &str) -> Result<bool, Ended> {
    let first = headers_of(url)?;
    let mut all = true;
    for wanted in SECURITY {
        let there = first.iter().any(|(name, _)| name.starts_with(wanted));
        all &= said(there, wanted.trim_end_matches('-'));
    }
    // Every project's CSP carries a nonce: none is a miss too.
    let one = nonce(&first);
    let two = nonce(&headers_of(url)?);
    let new = matches!((&one, &two), (Some(one), Some(two)) if one != two);
    all &= said(new, "the CSP's nonce new on a second request");
    Ok(all)
}

/// `n` requests, one curl, each its own `CF-Connecting-IP` where given
/// (`{i}` its number): the statuses counted, a line each.
fn burst(url: &str, n: u32, ip: Option<&str>) -> Result<bool, Ended> {
    if n == 0 {
        return Err(Ended::Wrong);
    }
    let mut args = Vec::new();
    for i in 1..=n {
        if i > 1 {
            args.push("--next".to_owned());
            args.extend(["-s".to_owned(), "-m".to_owned(), "10".to_owned()]);
        }
        args.extend([
            "-o".to_owned(),
            "/dev/null".to_owned(),
            "-w".to_owned(),
            "%{http_code}\\n".to_owned(),
        ]);
        if let Some(ip) = ip {
            args.push("-H".to_owned());
            args.push(format!(
                "CF-Connecting-IP: {}",
                ip.replace("{i}", &i.to_string())
            ));
        }
        args.push(url.to_owned());
    }
    let answer = curl(&args)?;
    let mut counted: BTreeMap<&str, u32> = BTreeMap::new();
    for status in answer.lines() {
        *counted.entry(status.trim()).or_default() += 1;
    }
    let answered: u32 = counted
        .iter()
        .filter(|(status, _)| **status != "000")
        .map(|(_, n)| n)
        .sum();
    for (status, count) in &counted {
        println!("{count:>6} {status}");
    }
    Ok(said(answered == n, &format!("{answered} of {n} answered")))
}

/// http and www, followed, end at https://<host>/ with a 200; the first
/// hop from http a 301 to https.
fn redirects(host: &str) -> Result<bool, Ended> {
    if host.contains('/') || host.is_empty() {
        return Err(Ended::Wrong);
    }
    let canonical = format!("https://{host}/");
    let first = curl(&[
        "-o".into(),
        "/dev/null".into(),
        "-w".into(),
        "%{http_code} %{redirect_url}".into(),
        format!("http://{host}/"),
    ])?;
    let mut all = said(
        first.trim() == format!("301 {canonical}"),
        &format!("http://{host}/ → {} (wanted 301 {canonical})", first.trim()),
    );
    for from in [
        format!("http://{host}/"),
        format!("https://www.{host}/"),
        format!("http://www.{host}/"),
    ] {
        let ended = curl(&[
            "-L".into(),
            "-o".into(),
            "/dev/null".into(),
            "-w".into(),
            "%{http_code} %{url_effective}".into(),
            from.clone(),
        ])?;
        all &= said(
            ended.trim() == format!("200 {canonical}"),
            &format!("{from} ends {} (wanted 200 {canonical})", ended.trim()),
        );
    }
    Ok(all)
}

/// The debug server started on `port` (else the release try's), sent a
/// TERM once it listens: its exit 0 within 30 s.
fn sigterm(settings: &Settings, port: Option<u16>) -> Result<bool, Ended> {
    let Some(release) = settings.release else {
        words::missing("probe", "release", "release");
        return Err(Ended::Wrong);
    };
    let Ok(root) = git::root() else {
        eprintln!("shared-ci probe: not in a git repo");
        return Err(Ended::Wrong);
    };
    let port = port.unwrap_or(release.try_port);
    let binary = release::target_dir(&root)
        .join("debug")
        .join(release.binary);
    if site::port_taken(port) {
        return Ok(said(false, &format!("port {port} is taken")));
    }
    if steps::watch_signals().is_err() {
        return Ok(said(false, "the signals not watched"));
    }
    // A group of its own: a Ctrl-C here is this probe's to pass on.
    let Ok(mut server) = steps::command(&binary)
        .arg("start")
        .env("PORT", port.to_string())
        .current_dir(&root)
        .stdin(Stdio::null())
        .process_group(0)
        .spawn()
    else {
        return Ok(said(
            false,
            &format!("{} did not start (built?)", binary.display()),
        ));
    };
    let up = Instant::now();
    while !site::port_taken(port) && up.elapsed() < Duration::from_secs(60) {
        if matches!(server.try_wait(), Ok(Some(_))) {
            return Ok(said(false, "the server ended before it listened"));
        }
        if steps::stopped() {
            let _ = server.kill();
            let _ = server.wait();
            return Err(Ended::Stopped);
        }
        thread::sleep(Duration::from_millis(200));
    }
    if !site::port_taken(port) {
        let _ = server.kill();
        let _ = server.wait();
        return Ok(said(false, &format!("not listening on {port} within 60 s")));
    }
    let Some(pid) = Pid::from_raw(i32::try_from(server.id()).unwrap_or(0)) else {
        return Ok(said(false, "no pid"));
    };
    let sent = Instant::now();
    kill_process(pid, Signal::TERM).ok();
    while sent.elapsed() < Duration::from_secs(30) {
        if let Ok(Some(status)) = server.try_wait() {
            let took = sent.elapsed().as_secs_f32();
            return Ok(said(
                status.success(),
                &format!("a TERM ended it in {took:.1} s, {status}"),
            ));
        }
        if steps::stopped() {
            let _ = server.kill();
            let _ = server.wait();
            return Err(Ended::Stopped);
        }
        thread::sleep(Duration::from_millis(100));
    }
    let _ = server.kill();
    let _ = server.wait();
    Ok(said(false, "still running 30 s after the TERM: killed"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wanted_status_is_three_digits_after_the_last_equals() {
        assert_eq!(wanted_of("/nope=404"), ("/nope", 404));
        assert_eq!(wanted_of("/"), ("/", 200));
        assert_eq!(wanted_of("/p?page=2"), ("/p?page=2", 200));
        assert_eq!(wanted_of("/s?q=abc"), ("/s?q=abc", 200));
        assert_eq!(wanted_of("/p?page=2=302"), ("/p?page=2", 302));
    }

    #[test]
    fn the_csps_nonce_is_read() {
        let headers = vec![(
            "content-security-policy".to_owned(),
            "default-src 'self'; script-src 'nonce-abc123' 'strict-dynamic'".to_owned(),
        )];
        assert_eq!(nonce(&headers).as_deref(), Some("abc123"));
        assert_eq!(nonce(&[]), None);
    }
}
