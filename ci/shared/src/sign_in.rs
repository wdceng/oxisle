//! `sign-in`: the scan's admin signed in as a person is, against the scan's
//! site on 127.0.0.1 at the scan's port (`scan-site`'s, or the one `scan`
//! started), by the project's `Scan.sign_in`: the admin seeded or signed
//! up, a fresh password, the password, then the code mailed, each mail read
//! from the scan's Mailpit. Every post names its own host as its `Origin`,
//! as the site's own page does, and goes to curl on its input, never on
//! the process list. Once a fresh site: the seeded link and the sign-up
//! are each good once. Prints the session cookie, `name=value`, which ZAP
//! puts on every request; exit 1 where it could not sign in, 2 on a wrong
//! call, 130 stopped.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::File,
    io::Read,
    path::Path,
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;

use crate::{Admin, Scan, SignIn, Site, git, site, steps, words};

/// How long a mail may take: the site sends it after its answer.
const MAILED_WITHIN: Duration = Duration::from_secs(10);

/// What a sign-in gave.
pub(crate) enum Signed {
    /// The session cookie, `name=value`.
    Cookie(String),
    /// Stopped by a TERM or an INT on the way.
    Stopped,
}

/// The word `sign-in`.
pub fn word(settings: &crate::Settings, args: &[OsString]) -> u8 {
    if args.len() != 1 {
        eprintln!("usage: cargo xtask sign-in, from the project's repo, the scan's site up");
        return 2;
    }
    let root = match git::root_for("sign-in") {
        Ok(root) => root,
        Err(code) => return code,
    };
    let Some(scan) = settings.scan else {
        return words::missing("sign-in", "scan", "scan");
    };
    let Some(site) = settings.site else {
        return words::missing("sign-in", "site", "site");
    };
    let Some(sign_in) = scan.sign_in else {
        return words::missing("sign-in", "admin", "scan.sign_in");
    };
    match signed(&root, &scan, &site, &sign_in) {
        Ok(Signed::Cookie(cookie)) => {
            println!("{cookie}");
            0
        }
        Ok(Signed::Stopped) => 130,
        Err(why) => {
            eprintln!("shared-ci sign-in: {why}");
            1
        }
    }
}

/// The admin signed in on the scan's site: its cookie, or why not; a
/// failure after a TERM or an INT, stopped.
pub(crate) fn signed(
    root: &Path,
    scan: &Scan,
    site: &Site,
    sign_in: &SignIn,
) -> Result<Signed, String> {
    match attempt(root, scan, site, sign_in) {
        Err(_) if steps::stopped() => Ok(Signed::Stopped),
        signed => signed,
    }
}

/// The sign-in's steps, a stop seen between them.
fn attempt(root: &Path, scan: &Scan, site: &Site, sign_in: &SignIn) -> Result<Signed, String> {
    let lane = root.join(site::SCAN_LANE);
    let port = scan.port;
    let mail = scan.mail.1;
    let password = fresh_password(sign_in.password.0, sign_in.password.1)?;
    let refused = |why: String| {
        format!(
            "the admin could not be signed in ({}/server.log, the Mailpit on {mail}): {why}",
            site::SCAN_LANE
        )
    };
    match sign_in.admin {
        Admin::Seeded { link } => {
            let seeded = site::seeded(&lane)?;
            let path = seeded
                .iter()
                .find(|(key, _)| key == link)
                .and_then(|(_, value)| link_path(value, port))
                .ok_or_else(|| {
                    format!(
                        "no one-time link for the admin ({link}) in {}/lane.env",
                        site::SCAN_LANE
                    )
                })?;
            // Its answer aside: a link already used is seen at the sign-in.
            let _ = post(
                port,
                &path,
                &[("password", &password), ("repeat", &password)],
                &mut Jar::default(),
            );
        }
        Admin::SignedUp {
            form,
            name,
            sql,
            welcome,
            verify,
        } => {
            // Its answer aside: an admin not made is said by the database,
            // with the post's own failure where it had one.
            let posted = post(
                port,
                form,
                &[
                    ("name", name),
                    ("email", sign_in.email),
                    ("password", &password),
                ],
                &mut Jar::default(),
            );
            made_admin(
                &lane.join(site.database),
                &sql.replace("{email}", sign_in.email),
            )
            .map_err(|why| match posted {
                Err(failed) => format!("{why} (the sign-up: {failed})"),
                Ok(()) => why,
            })?;
            if steps::stopped() {
                return Ok(Signed::Stopped);
            }
            let (_, text) = mailed(mail, sign_in.email, welcome).map_err(refused)?;
            let token = token_in(&text, verify)
                .ok_or_else(|| refused(format!("no {verify}?token= in the welcome mail")))?;
            post(port, verify, &[("token", token)], &mut Jar::default()).map_err(refused)?;
        }
    }
    if steps::stopped() {
        return Ok(Signed::Stopped);
    }
    let mut jar = Jar::default();
    post(
        port,
        sign_in.login.0,
        &[("email", sign_in.email), ("password", &password)],
        &mut jar,
    )
    .map_err(refused)?;
    let (subject, text) = mailed(mail, sign_in.email, sign_in.code_mail).map_err(refused)?;
    let code = six_digits(&subject)
        .or_else(|| six_digits(&text))
        .ok_or_else(|| refused(format!("no code in the mail \"{subject}\"")))?;
    if steps::stopped() {
        return Ok(Signed::Stopped);
    }
    post(port, sign_in.login.1, &[("code", code)], &mut jar).map_err(refused)?;
    jar.0
        .get(sign_in.cookie)
        .map(|value| Signed::Cookie(format!("{}={value}", sign_in.cookie)))
        .ok_or_else(|| refused(format!("no {} cookie after the code", sign_in.cookie)))
}

/// The cookies the site set, by name, as a browser keeps them.
#[derive(Default)]
struct Jar(BTreeMap<String, String>);

impl Jar {
    /// Each `Set-Cookie` in an answer's head kept, one with no value or
    /// `Max-Age=0` dropped.
    fn keep(&mut self, head: &str) {
        for line in head.lines() {
            let Some((field, set)) = line.split_once(':') else {
                continue;
            };
            if !field.trim().eq_ignore_ascii_case("set-cookie") {
                continue;
            }
            let mut parts = set.split(';');
            let Some((name, value)) = parts.next().and_then(|pair| pair.split_once('=')) else {
                continue;
            };
            let (name, value) = (name.trim(), value.trim());
            let gone =
                value.is_empty() || parts.any(|part| part.trim().eq_ignore_ascii_case("max-age=0"));
            if gone {
                self.0.remove(name);
            } else {
                self.0.insert(name.to_owned(), value.to_owned());
            }
        }
    }

    /// The `Cookie` header's value they make, none where there are none.
    fn header(&self) -> Option<String> {
        (!self.0.is_empty()).then(|| {
            self.0
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join("; ")
        })
    }
}

/// A value as curl's config quotes it.
pub(crate) fn quoted(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r");
    format!("\"{escaped}\"")
}

/// curl's config for a form posted to `path` on the site at `port`: its
/// `Host` and `Origin` the loopback's name (the site's cross-site check
/// passes a post whose `Origin` is its own `Host`), reached on 127.0.0.1,
/// the answer's head to the output, the body left.
fn post_config(port: u16, path: &str, fields: &[(&str, &str)], cookie: Option<String>) -> String {
    let host = format!("localhost:{port}");
    let mut lines = vec![
        format!("resolve = {}", quoted(&format!("{host}:127.0.0.1"))),
        "output = \"/dev/null\"".to_owned(),
        "dump-header = \"-\"".to_owned(),
        format!("header = {}", quoted(&format!("Origin: http://{host}"))),
    ];
    if let Some(cookie) = cookie {
        lines.push(format!("header = {}", quoted(&format!("Cookie: {cookie}"))));
    }
    for (name, value) in fields {
        lines.push(format!(
            "data-urlencode = {}",
            quoted(&format!("{name}={value}"))
        ));
    }
    lines.push(format!("url = {}", quoted(&format!("http://{host}{path}"))));
    lines.join("\n") + "\n"
}

/// A form posted with the jar's cookies, the answer's kept.
fn post(port: u16, path: &str, fields: &[(&str, &str)], jar: &mut Jar) -> Result<(), String> {
    let head = curl(&post_config(port, path, fields, jar.header()), path)?;
    jar.keep(&head);
    Ok(())
}

/// curl given `config` on its input: what it printed, or why not, named
/// by `what` (a path, never a secret).
fn curl(config: &str, what: &str) -> Result<String, String> {
    match steps::curl(&[], Some(config)) {
        Ok((true, said)) => Ok(said),
        Ok((false, _)) => Err(format!("curl {what}: no answer")),
        Err(e) => Err(format!("curl {what}: {e}")),
    }
}

/// A JSON answer of the Mailpit on `port` at `path`.
fn mailpit(port: u16, path: &str) -> Result<Value, String> {
    let url = format!("http://127.0.0.1:{port}{path}");
    let said = curl(&format!("url = {}\n", quoted(&url)), path)?;
    serde_json::from_str(&said).map_err(|e| format!("Mailpit's {path}: {e}"))
}

/// The id and subject of the newest mail to `to` whose subject holds
/// `subject`, in Mailpit's listing (newest first).
fn newest(listing: &Value, to: &str, subject: &str) -> Option<(String, String)> {
    listing["messages"].as_array()?.iter().find_map(|mail| {
        let sent_to = mail["To"]
            .as_array()?
            .iter()
            .any(|address| address["Address"] == to);
        let titled = mail["Subject"].as_str()?;
        (sent_to && titled.contains(subject))
            .then(|| Some((mail["ID"].as_str()?.to_owned(), titled.to_owned())))
            .flatten()
    })
}

/// The subject and the text of the newest mail to `to` whose subject holds
/// `subject`, waited for within [`MAILED_WITHIN`]; or why not, Mailpit's
/// last failure where it had one.
fn mailed(port: u16, to: &str, subject: &str) -> Result<(String, String), String> {
    let deadline = Instant::now() + MAILED_WITHIN;
    let mut why = format!("no mail \"{subject}\" to {to}");
    while Instant::now() < deadline && !steps::stopped() {
        match mailpit(port, "/api/v1/messages?limit=50") {
            Ok(listing) => {
                if let Some((id, titled)) = newest(&listing, to, subject) {
                    let mail = mailpit(port, &format!("/api/v1/message/{id}"))?;
                    let text = mail["Text"].as_str().unwrap_or_default().to_owned();
                    return Ok((titled, text));
                }
            }
            Err(said) => why = said,
        }
        thread::sleep(Duration::from_millis(500));
    }
    Err(why)
}

/// A one-time link's path, the site's own address before it left.
fn link_path(link: &str, port: u16) -> Option<String> {
    let path = [
        format!("http://localhost:{port}"),
        format!("http://127.0.0.1:{port}"),
    ]
    .iter()
    .find_map(|own| link.strip_prefix(own.as_str()))
    .unwrap_or(link);
    (path.starts_with('/') && path.len() > 1).then(|| path.to_owned())
}

/// The token in a mail's text after `<verify>?token=`, up to a space or an
/// `&`.
fn token_in<'a>(text: &'a str, verify: &str) -> Option<&'a str> {
    let (_, after) = text.split_once(&format!("{verify}?token="))?;
    let token = after
        .split(|c: char| c.is_whitespace() || c == '&')
        .next()?;
    (!token.is_empty()).then_some(token)
}

/// The first six digits in a row, neither more nor fewer.
fn six_digits(text: &str) -> Option<&str> {
    text.split(|c: char| !c.is_ascii_digit())
        .find(|run| run.len() == 6)
}

/// A fresh password of `length` of `letters`, from the system's randomness.
fn fresh_password(letters: &str, length: usize) -> Result<String, String> {
    let letters = letters.as_bytes();
    if letters.is_empty() || !letters.is_ascii() || length == 0 {
        return Err("the sign-in's password: no letters or no length".to_owned());
    }
    let mut random = vec![0_u8; length];
    File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut random))
        .map_err(|e| format!("/dev/urandom: {e}"))?;
    Ok(random
        .iter()
        .map(|byte| char::from(letters[usize::from(*byte) % letters.len()]))
        .collect())
}

/// `sql` run in the scan's database by sqlite3: it changed one row.
fn made_admin(database: &Path, sql: &str) -> Result<(), String> {
    // The site is up and may be writing: its lock waited for.
    let out = steps::command("sqlite3")
        .args(["-cmd", ".timeout 5000"])
        .arg(database)
        .arg(format!("{sql}; SELECT changes();"))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("the admin could not be made: sqlite3: {e}"))?;
    let changed = String::from_utf8_lossy(&out.stdout);
    if out.status.success() && changed.trim() == "1" {
        Ok(())
    } else {
        Err(format!(
            "the admin could not be made: sqlite3 changed {} rows in {}: {}",
            changed.trim(),
            database.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jar_keeps_each_cookie_and_drops_one_ended() {
        let mut jar = Jar::default();
        assert_eq!(jar.header(), None);
        jar.keep("HTTP/1.1 303 See Other\r\nset-cookie: waiting=w1; Path=/; HttpOnly\r\nSet-Cookie: other=o\r\n\r\n");
        assert_eq!(jar.header().as_deref(), Some("other=o; waiting=w1"));
        jar.keep("Set-Cookie: waiting=; Max-Age=0\nSet-Cookie: session=s1; Secure\n");
        assert_eq!(jar.header().as_deref(), Some("other=o; session=s1"));
    }

    #[test]
    fn a_post_names_its_own_host_as_its_origin() {
        let config = post_config(
            5181,
            "/login",
            &[("email", "a@example.com"), ("password", "p&q\"\\")],
            Some("waiting=w1".to_owned()),
        );
        assert_eq!(
            config,
            "resolve = \"localhost:5181:127.0.0.1\"\n\
             output = \"/dev/null\"\n\
             dump-header = \"-\"\n\
             header = \"Origin: http://localhost:5181\"\n\
             header = \"Cookie: waiting=w1\"\n\
             data-urlencode = \"email=a@example.com\"\n\
             data-urlencode = \"password=p&q\\\"\\\\\"\n\
             url = \"http://localhost:5181/login\"\n"
        );
    }

    /// curl reads the config as written: a quote and a backslash in a value
    /// reach the site as they are.
    #[test]
    fn curl_reads_a_quoted_value_back() {
        let config = format!(
            "get\ndata-urlencode = {}\nurl = \"file:///dev/null\"\n",
            quoted("p=a\"b\\c")
        );
        let (_, said) = steps::curl(
            &["-o", "/dev/null", "-w", "%{url_effective}"],
            Some(&config),
        )
        .expect("curl runs");
        assert_eq!(said.to_lowercase(), "file:///dev/null?p=a%22b%5cc");
    }

    #[test]
    fn the_mail_is_the_newest_to_the_admin_with_its_subject() {
        let listing = serde_json::json!({ "messages": [
            { "ID": "a", "Subject": "Your sign-in code", "To": [{ "Address": "other@example.com" }] },
            { "ID": "b", "Subject": "Welcome to App", "To": [{ "Address": "admin@example.com" }] },
            { "ID": "c", "Subject": "Your sign-in code", "To": [{ "Address": "admin@example.com" }] },
            { "ID": "d", "Subject": "Your sign-in code", "To": [{ "Address": "admin@example.com" }] },
        ]});
        assert_eq!(
            newest(&listing, "admin@example.com", "sign-in code"),
            Some(("c".to_owned(), "Your sign-in code".to_owned()))
        );
        assert_eq!(
            newest(&listing, "admin@example.com", "Welcome").map(|(id, _)| id),
            Some("b".to_owned())
        );
        assert_eq!(
            newest(&serde_json::json!({}), "admin@example.com", "x"),
            None
        );
    }

    #[test]
    fn the_link_the_token_and_the_code_are_read() {
        assert_eq!(
            link_path("http://localhost:3128/password/a_b-1", 3128).as_deref(),
            Some("/password/a_b-1")
        );
        assert_eq!(
            link_path("http://127.0.0.1:3128/password/x", 3128).as_deref(),
            Some("/password/x")
        );
        assert_eq!(link_path("http://localhost:3128", 3128), None);
        assert_eq!(
            token_in(
                "Press:\n\nhttp://localhost:5181/verify?token=ab-C_1&x=y\n",
                "/verify"
            ),
            Some("ab-C_1")
        );
        assert_eq!(
            token_in("http://localhost/verify?token=\n", "/verify"),
            None
        );
        assert_eq!(six_digits("Shop: kod za prijavu: 042917"), Some("042917"));
        assert_eq!(six_digits("12345 or 1234567"), None);
    }

    #[test]
    fn a_fresh_password_is_of_its_letters_and_length() {
        let password = fresh_password("bcd23", 24).expect("a password");
        assert_eq!(password.len(), 24);
        assert!(
            password.bytes().all(|byte| b"bcd23".contains(&byte)),
            "{password}"
        );
        assert_ne!(fresh_password("bcd23", 24).expect("another"), password);
        assert!(fresh_password("", 24).is_err());
        assert!(fresh_password("bcd", 0).is_err());
    }
}
