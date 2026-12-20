//! `sign-in`: the scan's admin (security/README.md), run by shared CI's
//! `cargo xtask scan` (its `sign_in_command`) against the site `scan-site`
//! started (SCAN_SITE). Signed up through the form, made an admin in the
//! database as the browser tests make theirs (e2e/src/accounts.rs,
//! `make_admin`: the command line's task sends its mail from a job its
//! process ends before), then signed in as a person is: the welcome mail's
//! link pressed, the password, the mailed code, each mail read from the
//! scan's Mailpit. Prints its session cookie, `session=<value>`, which ZAP
//! puts on every request; nothing, exit 1, where it could not sign in.

use crate::{SCAN_MAIL, http};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::net::SocketAddr;
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

/// The scan's admin, signed up afresh in each scan's database.
const ADMIN: &str = "scan-admin@example.com";
const NAME: &str = "Scan Admin";
/// The scan's site's folder and database, shared CI's `scan-site`'s.
const LANE: &str = "target/security";
const DATABASE: &str = "target/security/app_e2e.sqlite";
/// How long a mail may take: the site sends it after its answer.
const MAILED_WITHIN: Duration = Duration::from_secs(10);
/// A password's letters, URL-safe, as `secrets.token_urlsafe` gave.
const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
/// A password's length, within the site's 8 to 128 (src/models/users.rs).
const PASSWORD_LENGTH: usize = 32;

/// The cookies the site set, by name, as a browser keeps them.
#[derive(Default)]
struct Jar(BTreeMap<String, String>);

impl Jar {
    /// Each `Set-Cookie` of `answer` kept, one with no value or `Max-Age=0`
    /// dropped.
    fn keep(&mut self, answer: &http::Answer) {
        for set in answer.all("Set-Cookie") {
            let mut parts = set.split(';');
            let Some((name, value)) = parts.next().and_then(|pair| pair.split_once('=')) else {
                continue;
            };
            let gone =
                value.is_empty() || parts.any(|part| part.trim().eq_ignore_ascii_case("max-age=0"));
            if gone {
                self.0.remove(name.trim());
            } else {
                self.0
                    .insert(name.trim().to_string(), value.trim().to_string());
            }
        }
    }

    /// The `Cookie` header they make, none where there are none.
    fn header(&self) -> Option<(&'static str, String)> {
        if self.0.is_empty() {
            return None;
        }
        let pairs: Vec<String> = self
            .0
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        Some(("Cookie", pairs.join("; ")))
    }
}

/// The site's address from SCAN_SITE, `http://<ip>:<port>`.
fn site_address(scan_site: &str) -> Result<SocketAddr, String> {
    scan_site
        .strip_prefix("http://")
        .map(|rest| rest.trim_end_matches('/'))
        .and_then(|rest| rest.parse().ok())
        .ok_or_else(|| format!("SCAN_SITE={scan_site}: not http://<ip>:<port>"))
}

/// A fresh password of [`PASSWORD_LENGTH`] of [`LETTERS`], from the
/// system's randomness (64 letters: each byte maps evenly).
fn fresh_password() -> Result<String, String> {
    let mut random = [0_u8; PASSWORD_LENGTH];
    File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut random))
        .map_err(|e| format!("/dev/urandom: {e}"))?;
    let count = LETTERS.len();
    Ok(random
        .iter()
        .map(|byte| char::from(LETTERS[usize::from(*byte) % count]))
        .collect())
}

/// A form posted to `path` as the site's own page posts it (its `Origin`
/// the request's own host, the cross-site check's), with the jar's
/// cookies, the answer's kept.
fn post(
    site: &SocketAddr,
    path: &str,
    fields: &[(&str, &str)],
    jar: &mut Jar,
) -> Result<(), String> {
    let mut headers = vec![
        ("Origin", format!("http://{}", http::host(site))),
        (
            "Content-Type",
            "application/x-www-form-urlencoded".to_string(),
        ),
    ];
    headers.extend(jar.header());
    let answer = http::request(site, "POST", path, &headers, http::form(fields).as_bytes())?;
    jar.keep(&answer);
    Ok(())
}

/// The admin made an admin, by its email, in the scan's database.
fn make_admin() -> Result<(), String> {
    let sql = format!("UPDATE users SET role = 'admin' WHERE email = '{ADMIN}'; SELECT changes();");
    let out = Command::new("sqlite3")
        .args([DATABASE, sql.as_str()])
        .output()
        .map_err(|e| format!("the admin could not be made: sqlite3: {e}"))?;
    let changed = String::from_utf8_lossy(&out.stdout);
    if out.status.success() && changed.trim() == "1" {
        Ok(())
    } else {
        Err(format!(
            "the admin could not be made: sqlite3 changed {} rows: {}",
            changed.trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// The id of the newest mail to `to` whose subject holds `subject`, in
/// Mailpit's listing (newest first), `None` where there is none yet.
fn newest_id(listing: &serde_json::Value, to: &str, subject: &str) -> Option<String> {
    listing["messages"].as_array()?.iter().find_map(|mail| {
        let sent_to = mail["To"]
            .as_array()?
            .iter()
            .any(|address| address["Address"] == to);
        let titled = mail["Subject"].as_str()?.contains(subject);
        (sent_to && titled)
            .then(|| mail["ID"].as_str().map(str::to_string))
            .flatten()
    })
}

/// A JSON answer of Mailpit's at `path`.
fn mailpit(address: &SocketAddr, path: &str) -> Result<serde_json::Value, String> {
    let answer = http::request(address, "GET", path, &[], &[])?;
    if !answer.ok() {
        return Err(format!("Mailpit's {path}: {}", answer.status));
    }
    serde_json::from_slice(&answer.body).map_err(|e| format!("Mailpit's {path}: {e}"))
}

/// The text of the newest mail to the admin whose subject holds `subject`,
/// waited for within [`MAILED_WITHIN`]; or why not, Mailpit's last failure
/// where it had one.
fn mail_text(address: &SocketAddr, subject: &str) -> Result<String, String> {
    let deadline = Instant::now() + MAILED_WITHIN;
    let mut why = format!("no mail \"{subject}\"");
    while Instant::now() < deadline {
        match mailpit(address, "/api/v1/messages?limit=50") {
            Ok(listing) => {
                if let Some(id) = newest_id(&listing, ADMIN, subject) {
                    let mail = mailpit(address, &format!("/api/v1/message/{id}"))?;
                    return mail["Text"]
                        .as_str()
                        .map(str::to_string)
                        .ok_or_else(|| format!("mail \"{subject}\": no text"));
                }
            }
            Err(said) => why = said,
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err(why)
}

/// The welcome mail's verify token: the link's `token=` up to a space or
/// an `&`.
fn verify_token(text: &str) -> Option<&str> {
    let (_, after) = text.split_once("verify?token=")?;
    let token = after
        .split(|c: char| c.is_whitespace() || c == '&')
        .next()?;
    (!token.is_empty()).then_some(token)
}

/// The sign-in mail's code: its first six digits in a row.
fn six_digits(text: &str) -> Option<&str> {
    text.split(|c: char| !c.is_ascii_digit())
        .find(|run| run.len() == 6)
}

fn sign_in() -> Result<String, String> {
    let scan_site = std::env::var("SCAN_SITE")
        .map_err(|_| "SCAN_SITE, the site's address, is shared CI's scan's to give".to_string())?;
    let site = site_address(&scan_site)?;
    let mail = SocketAddr::from(([127, 0, 0, 1], SCAN_MAIL.1));
    let password = fresh_password()?;
    // Its answer aside: an admin not made is said by the database.
    let _ = post(
        &site,
        "/register",
        &[("name", NAME), ("email", ADMIN), ("password", &password)],
        &mut Jar::default(),
    );
    make_admin()?;
    // Why, after the words every failure below starts with.
    let refused = |why: &str| {
        format!(
            "the admin could not be signed in ({LANE}/server.log, the Mailpit on {}): {why}",
            SCAN_MAIL.1
        )
    };
    let welcome = mail_text(&mail, "Welcome to").map_err(|e| refused(&e))?;
    let token = verify_token(&welcome).ok_or_else(|| refused("no verify link in the welcome"))?;
    post(&site, "/verify", &[("token", token)], &mut Jar::default()).map_err(|e| refused(&e))?;
    let mut jar = Jar::default();
    post(
        &site,
        "/login",
        &[("email", ADMIN), ("password", &password)],
        &mut jar,
    )
    .map_err(|e| refused(&e))?;
    let mailed = mail_text(&mail, "sign-in code").map_err(|e| refused(&e))?;
    let code = six_digits(&mailed).ok_or_else(|| refused("no code in the sign-in mail"))?;
    post(&site, "/login/code", &[("code", code)], &mut jar).map_err(|e| refused(&e))?;
    jar.0
        .get("session")
        .map(|session| format!("session={session}"))
        .ok_or_else(|| refused("no session cookie after the code"))
}

/// `sign-in`: the session cookie printed, or why not, exit 1.
pub fn run(args: &[String]) -> ExitCode {
    if !args.is_empty() {
        eprintln!("usage: cargo xtask sign-in (SCAN_SITE set)");
        return ExitCode::from(2);
    }
    match sign_in() {
        Ok(session) => {
            println!("{session}");
            ExitCode::SUCCESS
        }
        Err(said) => {
            eprintln!("{said}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jar_keeps_each_cookie_and_drops_one_ended() {
        let mut jar = Jar::default();
        let answer = |sets: &[&str]| http::Answer {
            status: 303,
            headers: sets
                .iter()
                .map(|set| ("Set-Cookie".to_string(), (*set).to_string()))
                .collect(),
            body: Vec::new(),
        };
        assert_eq!(jar.header(), None);
        jar.keep(&answer(&["waiting=w1; Path=/; HttpOnly", "other=o"]));
        assert_eq!(
            jar.header(),
            Some(("Cookie", "other=o; waiting=w1".to_string()))
        );
        jar.keep(&answer(&["waiting=; Max-Age=0", "session=s1; Secure"]));
        assert_eq!(
            jar.header(),
            Some(("Cookie", "other=o; session=s1".to_string()))
        );
    }

    #[test]
    fn the_mail_is_the_admins_newest_with_its_subject() {
        let listing = serde_json::json!({ "messages": [
            { "ID": "a", "Subject": "Your sign-in code for App", "To": [{ "Address": "other@example.com" }] },
            { "ID": "b", "Subject": "Welcome to App", "To": [{ "Address": ADMIN }] },
            { "ID": "c", "Subject": "Your sign-in code for App", "To": [{ "Address": ADMIN }] },
            { "ID": "d", "Subject": "Your sign-in code for App", "To": [{ "Address": ADMIN }] },
        ]});
        assert_eq!(
            newest_id(&listing, ADMIN, "sign-in code").as_deref(),
            Some("c")
        );
        assert_eq!(
            newest_id(&listing, ADMIN, "Welcome to").as_deref(),
            Some("b")
        );
        assert_eq!(newest_id(&serde_json::json!({}), ADMIN, "Welcome to"), None);
    }

    #[test]
    fn the_token_and_the_code_are_read_from_their_mails() {
        assert_eq!(
            verify_token("Press:\n\nhttp://localhost:5181/verify?token=ab-C_1&x=y\n"),
            Some("ab-C_1")
        );
        assert_eq!(verify_token("http://localhost/verify?token=\n"), None);
        assert_eq!(
            six_digits("Your sign-in code: 042917\n\nIt works for 10 minutes"),
            Some("042917")
        );
        assert_eq!(six_digits("12345 or 1234567"), None);
    }

    #[test]
    fn a_fresh_password_is_long_enough_and_url_safe() {
        let password = fresh_password().expect("a password");
        assert_eq!(password.len(), PASSWORD_LENGTH);
        assert!(
            password.bytes().all(|byte| LETTERS.contains(&byte)),
            "{password}"
        );
        assert_eq!(LETTERS.len(), 64);
        assert_ne!(fresh_password().expect("another"), password);
    }

    /// The cross-site check passes a post whose `Origin` is its own `Host`
    /// alone (src/middleware/cross_site.rs): the address SCAN_SITE names
    /// (127.0.0.1) is never the `Origin`.
    #[test]
    fn a_post_names_its_own_host_as_its_origin() {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let site = listener.local_addr().expect("its address");
        let asked = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("asked");
            // The head and the body come in two writes: read to the body.
            let mut asked = Vec::new();
            let mut read = [0_u8; 1024];
            while !asked.ends_with(b"example.com") {
                let count = stream.read(&mut read).expect("read");
                assert!(count > 0, "{}", String::from_utf8_lossy(&asked));
                asked.extend_from_slice(&read[..count]);
            }
            let _ = stream.write_all(
                b"HTTP/1.1 303 See Other\r\nSet-Cookie: session=s1; Path=/\r\nContent-Length: 0\r\n\r\n",
            );
            String::from_utf8_lossy(&asked).into_owned()
        });
        let mut jar = Jar::default();
        post(&site, "/login", &[("email", ADMIN)], &mut jar).expect("posted");
        let asked = asked.join().expect("answered");
        let header = |name: &str| {
            asked
                .lines()
                .find_map(|line| line.strip_prefix(name))
                .map(str::trim)
                .unwrap_or_default()
                .to_string()
        };
        assert_eq!(header("Origin:"), format!("http://{}", header("Host:")));
        assert!(asked.ends_with("email=scan-admin%40example.com"), "{asked}");
        assert_eq!(jar.0.get("session").map(String::as_str), Some("s1"));
    }

    #[test]
    fn the_scans_site_is_read_from_its_address() {
        assert_eq!(
            site_address("http://127.0.0.1:5181").map(|a| a.port()),
            Ok(5181)
        );
        assert!(site_address("localhost:5181").is_err());
    }
}
