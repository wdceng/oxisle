//! The few plain HTTP requests xtask's words make of a run's own site and
//! Mailpit on this Mac: one connection a request, the answer read whole.
//! Nothing outside the loopback.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// An answer: its status, its headers as given, its body.
pub struct Answer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Answer {
    /// Every value of the header `name`, any case.
    pub fn all(&self, name: &str) -> impl Iterator<Item = &str> {
        self.headers
            .iter()
            .filter(move |(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// A 2xx or a 3xx, as curl's `-f` lets through.
    pub fn ok(&self) -> bool {
        (200..400).contains(&self.status)
    }
}

/// The `Host` every request names: the loopback's name and `address`'s
/// port. A post's `Origin` is `http://` and this, or the site's cross-site
/// check refuses it.
pub fn host(address: &SocketAddr) -> String {
    format!("localhost:{}", address.port())
}

/// `method` of `path` at `address`, its `Host` [`host`], `headers` and
/// `body` sent as given.
pub fn request(
    address: &SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, String)],
    body: &[u8],
) -> Result<Answer, String> {
    let mut stream = TcpStream::connect_timeout(address, Duration::from_secs(1))
        .map_err(|e| format!("{address}: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| format!("{address}: {e}"))?;
    // HTTP/1.1, as curl asks, closed after the answer: some servers
    // (chromedriver) refuse 1.0.
    let mut asked = format!(
        "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
        host(address)
    );
    for (name, value) in headers {
        asked.push_str(&format!("{name}: {value}\r\n"));
    }
    if !body.is_empty() || method == "POST" {
        asked.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    asked.push_str("\r\n");
    stream
        .write_all(asked.as_bytes())
        .and_then(|()| stream.write_all(body))
        .map_err(|e| format!("{address}{path}: {e}"))?;
    // Read until the answer is whole, by its length or its last chunk, or
    // the server closes: a server may keep the connection open after its
    // answer, `Connection: close` or not.
    let mut answer = Vec::new();
    let mut read = [0_u8; 8192];
    loop {
        let count = stream
            .read(&mut read)
            .map_err(|e| format!("{address}{path}: {e}"))?;
        if count == 0 {
            return parse(&answer, true).ok_or_else(|| format!("{address}{path}: no HTTP answer"));
        }
        answer.extend_from_slice(&read[..count]);
        if let Some(whole) = parse(&answer, false) {
            return Ok(whole);
        }
    }
}

/// An answer read apart, a chunked body put together; `None` where it is
/// no HTTP answer, or, before the server closed (`ended` false), not yet
/// whole.
fn parse(answer: &[u8], ended: bool) -> Option<Answer> {
    let end = answer.windows(4).position(|four| four == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&answer[..end]).ok()?;
    let mut lines = head.split("\r\n");
    let status: u16 = lines.next()?.split(' ').nth(1)?.parse().ok()?;
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_string(), value.trim().to_string()))
        .collect();
    let raw = &answer[end + 4..];
    let header = |wanted: &str| {
        headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
            .map(|(_, value)| value.as_str())
    };
    let body = if matches!(status, 100..=199 | 204 | 304) {
        Vec::new()
    } else if header("Transfer-Encoding").is_some_and(|value| value.eq_ignore_ascii_case("chunked"))
    {
        unchunked(raw)?
    } else if let Some(length) = header("Content-Length").and_then(|value| value.parse().ok()) {
        match raw.get(..length) {
            Some(whole) => whole.to_vec(),
            None if ended => raw.to_vec(),
            None => return None,
        }
    } else if ended {
        raw.to_vec()
    } else {
        return None;
    };
    Some(Answer {
        status,
        headers,
        body,
    })
}

/// A chunked body's chunks, one after another; `None` where it breaks off.
fn unchunked(mut raw: &[u8]) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let line_end = raw.windows(2).position(|two| two == b"\r\n")?;
        let size_text = std::str::from_utf8(&raw[..line_end]).ok()?;
        let size = usize::from_str_radix(size_text.split(';').next()?.trim(), 16).ok()?;
        raw = &raw[line_end + 2..];
        if size == 0 {
            return Some(body);
        }
        body.extend_from_slice(raw.get(..size)?);
        raw = raw.get(size + 2..)?;
    }
}

/// A form's fields, `application/x-www-form-urlencoded`.
pub fn form(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(name, value)| format!("{}={}", encoded(name), encoded(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// `text` percent-encoded but its letters, digits and `-._~`.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_read_apart_with_every_header() {
        let read = parse(
            b"HTTP/1.1 303 See Other\r\nSet-Cookie: a=1; Path=/\r\nset-cookie: b=2\r\n\r\nbody",
            true,
        )
        .expect("an answer");
        assert_eq!(read.status, 303);
        assert!(read.ok());
        assert_eq!(
            read.all("Set-Cookie").collect::<Vec<_>>(),
            ["a=1; Path=/", "b=2"]
        );
        assert_eq!(read.body, b"body");
        assert!(parse(b"nothing", true).is_none());
    }

    #[test]
    fn an_answer_is_whole_at_its_length_and_not_before() {
        let head = b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\n";
        assert!(parse(&[&head[..], b"ab"].concat(), false).is_none());
        let whole = parse(&[&head[..], b"abcd"].concat(), false).expect("whole");
        assert_eq!(whole.body, b"abcd");
        assert!(parse(b"HTTP/1.1 200 OK\r\n\r\nopen", false).is_none());
    }

    /// A server that answers and keeps the connection open: the answer is
    /// read at its length, never waited out to the timeout.
    #[test]
    fn a_server_keeping_the_connection_open_answers_at_once() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = listener.local_addr().expect("its address");
        let (done, ended) = std::sync::mpsc::channel::<()>();
        let answer = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut asked = [0_u8; 256];
                let _ = stream.read(&mut asked);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
                let _ = ended.recv();
            }
        });
        let started = std::time::Instant::now();
        let answered = request(&address, "GET", "/status", &[], &[]).expect("answered");
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert_eq!(answered.body, b"ok");
        let _ = done.send(());
        answer.join().expect("answered");
    }

    #[test]
    fn a_chunked_body_is_put_together() {
        let read = parse(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\n{\"a\"\r\n3;x=y\r\n:1}\r\n0\r\n\r\n",
            false,
        )
        .expect("an answer");
        assert_eq!(read.body, b"{\"a\":1}");
        assert!(
            parse(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n9\r\nshort",
                true
            )
            .is_none()
        );
    }

    #[test]
    fn a_form_is_encoded_as_a_browser_posts_it() {
        assert_eq!(
            form(&[("email", "admin@example.com"), ("q", "a b&c")]),
            "email=admin%40example.com&q=a%20b%26c"
        );
    }
}
