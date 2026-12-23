//! Minimal, defensive HTTP/1.1 for a loopback-only, read-only server:
//! parse a GET/HEAD request head, check the Host header, build responses.
//! No request bodies are accepted and every response closes the connection.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// Largest request head accepted (431 above this).
const MAX_HEAD: usize = 16 * 1024;
/// Longest request target accepted (414 above this).
const MAX_TARGET: usize = 2048;
/// Longest a single read may wait (an idle client), and never past the
/// request's deadline.
pub const READ_TIMEOUT: Duration = Duration::from_secs(2);

/// Something a request is read from, whose reads can be given a timeout:
/// so no read waits past the request's deadline.
pub trait TimedRead: Read {
    fn set_timeout(&mut self, _timeout: Duration) {}
}

impl TimedRead for TcpStream {
    fn set_timeout(&mut self, timeout: Duration) {
        let _ = self.set_read_timeout(Some(timeout));
    }
}

impl TimedRead for &[u8] {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Head,
}

#[derive(Debug, Clone)]
pub struct Request {
    pub method: Method,
    /// Path without the query string. Never percent-decoded: routes match
    /// exact ASCII segments, so encoded tricks simply don't match.
    pub path: String,
    pub headers: Vec<(String, String)>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    TooLarge,
    UriTooLong,
    BadRequest(&'static str),
    Method,
    /// The client sent nothing useful before the deadline, or hung up.
    Closed,
}

impl ParseError {
    /// The response to send, if any (closed connections get none).
    pub fn response(&self) -> Option<Response> {
        Some(match self {
            ParseError::TooLarge => Response::error(431, "too_large", "request head too large"),
            ParseError::UriTooLong => {
                Response::error(414, "uri_too_long", "request target too long")
            }
            ParseError::BadRequest(why) => Response::error(400, "bad_request", why),
            ParseError::Method => Response::error(405, "method_not_allowed", "only GET and HEAD")
                .with_header("Allow", "GET, HEAD"),
            ParseError::Closed => return None,
        })
    }
}

/// Read and parse one request head before `deadline`: each read waits at
/// most [`READ_TIMEOUT`], and never past the deadline, so a client that
/// trickles bytes holds a connection for the deadline at most.
pub fn read_request(r: &mut impl TimedRead, deadline: Instant) -> Result<Request, ParseError> {
    let mut buf: Vec<u8> = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let end = loop {
        if let Some(i) = find_head_end(&buf) {
            break i;
        }
        if buf.len() > MAX_HEAD {
            return Err(ParseError::TooLarge);
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(ParseError::Closed);
        }
        let left = deadline - now;
        r.set_timeout(left.min(READ_TIMEOUT).max(Duration::from_millis(1)));
        match r.read(&mut chunk) {
            Ok(0) => return Err(ParseError::Closed),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => return Err(ParseError::Closed),
        }
    };
    if end > MAX_HEAD {
        return Err(ParseError::TooLarge);
    }
    let head = std::str::from_utf8(&buf[..end])
        .map_err(|_| ParseError::BadRequest("request head is not UTF-8"))?;
    parse_head(head)
}

fn find_head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn parse_head(head: &str) -> Result<Request, ParseError> {
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split(' ');
    let (method, target, version) = match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(m), Some(t), Some(v), None) => (m, t, v),
        _ => return Err(ParseError::BadRequest("malformed request line")),
    };
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(ParseError::BadRequest("unsupported HTTP version"));
    }
    let method = match method {
        "GET" => Method::Get,
        "HEAD" => Method::Head,
        _ => return Err(ParseError::Method),
    };
    if target.len() > MAX_TARGET {
        return Err(ParseError::UriTooLong);
    }
    if !target.starts_with('/') {
        return Err(ParseError::BadRequest("request target must be a path"));
    }
    let path = target.split('?').next().unwrap_or("/").to_string();

    let mut headers = Vec::new();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            return Err(ParseError::BadRequest("malformed header"));
        };
        if headers.len() >= 100 {
            return Err(ParseError::TooLarge);
        }
        headers.push((name.trim().to_string(), value.trim().to_string()));
    }
    let req = Request {
        method,
        path,
        headers,
    };
    let hosts = req
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("host"))
        .count();
    if hosts != 1 {
        return Err(ParseError::BadRequest(
            "exactly one Host header is required",
        ));
    }
    let has_body = req
        .header("content-length")
        .is_some_and(|v| v.trim() != "0")
        || req.header("transfer-encoding").is_some();
    if has_body {
        return Err(ParseError::BadRequest("requests must not have a body"));
    }
    Ok(req)
}

/// Accept only loopback names on our port: the defence against DNS
/// rebinding (a malicious page whose domain resolves to 127.0.0.1).
pub fn host_allowed(host: &str, port: u16) -> bool {
    let host = host.trim().to_ascii_lowercase();
    ["127.0.0.1", "localhost", "[::1]"]
        .iter()
        .any(|name| host == *name || host == format!("{name}:{port}"))
}

/// If the browser sent an Origin, it must be this server.
pub fn origin_allowed(origin: Option<&str>, port: u16) -> bool {
    match origin {
        None => true,
        Some(o) => {
            let o = o.trim().to_ascii_lowercase();
            o == format!("http://127.0.0.1:{port}") || o == format!("http://localhost:{port}")
        }
    }
}

/// Fetch Metadata (`Sec-Fetch-Site`, sent by every current browser): only
/// this page itself (`same-origin`) or the person (`none`: typed, a
/// bookmark, `auto dashboard` opening it) may ask. Another site's page,
/// even one on this computer (`same-site`: another localhost port), can
/// send blind GETs with no Origin header (`<img>`, `no-cors` fetches) that
/// pass the other checks; they are refused here. The one exception is a
/// plain link from elsewhere to the dashboard's page (a top-level
/// navigation), which the other site can't read. No header: not a browser.
pub fn fetch_site_allowed(site: Option<&str>, mode: Option<&str>, path: &str) -> bool {
    let Some(site) = site.map(|s| s.trim().to_ascii_lowercase()) else {
        return true;
    };
    if site == "same-origin" || site == "none" {
        return true;
    }
    let navigate = mode.is_some_and(|m| m.trim().eq_ignore_ascii_case("navigate"));
    navigate && (path == "/" || path == "/index.html")
}

/// Content Security Policy: our own files only, no inline script or style.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
                   connect-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    pub headers: Vec<(&'static str, String)>,
}

impl Response {
    pub fn new(status: u16, content_type: &'static str, body: Vec<u8>) -> Response {
        Response {
            status,
            content_type,
            body,
            headers: Vec::new(),
        }
    }

    pub fn json(status: u16, value: &serde_json::Value) -> Response {
        Response::new(
            status,
            "application/json; charset=utf-8",
            serde_json::to_vec(value).unwrap_or_default(),
        )
    }

    pub fn error(status: u16, code: &str, message: &str) -> Response {
        Response::json(
            status,
            &serde_json::json!({ "error": { "code": code, "message": message } }),
        )
    }

    pub fn text(status: u16, text: &str) -> Response {
        Response::new(
            status,
            "text/plain; charset=utf-8",
            text.as_bytes().to_vec(),
        )
    }

    pub fn with_header(mut self, name: &'static str, value: impl Into<String>) -> Response {
        self.headers.push((name, value.into()));
        self
    }

    /// Serialise the response; HEAD gets headers only.
    pub fn write_to(&self, w: &mut impl Write, head_only: bool) -> std::io::Result<()> {
        let mut head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\
             Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
             Cross-Origin-Resource-Policy: same-origin\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: {CSP}\r\n",
            self.status,
            reason(self.status),
            self.content_type,
            self.body.len()
        );
        for (k, v) in &self.headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");
        w.write_all(head.as_bytes())?;
        if !head_only {
            w.write_all(&self.body)?;
        }
        w.flush()
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        414 => "URI Too Long",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn parse(raw: &str) -> Result<Request, ParseError> {
        read_request(&mut raw.as_bytes(), Instant::now() + Duration::from_secs(1))
    }

    /// Yields a few bytes per read, like a slow network.
    struct Trickle<'a>(&'a [u8]);
    impl TimedRead for Trickle<'_> {}
    impl Read for Trickle<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.len().min(3).min(buf.len());
            buf[..n].copy_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(n)
        }
    }

    #[test]
    fn parses_get_and_head() {
        let r = parse("GET /api/runs?x=1 HTTP/1.1\r\nHost: 127.0.0.1:7410\r\n\r\n").unwrap();
        assert_eq!((r.method, r.path.as_str()), (Method::Get, "/api/runs"));
        assert_eq!(r.header("HOST"), Some("127.0.0.1:7410"));
        let r = parse("HEAD / HTTP/1.0\r\nhost: localhost\r\n\r\n").unwrap();
        assert_eq!(r.method, Method::Head);
        let raw = b"GET / HTTP/1.1\r\nHost: localhost:7410\r\n\r\n";
        let r = read_request(&mut Trickle(raw), Instant::now() + Duration::from_secs(1)).unwrap();
        assert_eq!(r.path, "/");
    }

    #[test]
    fn rejects_bad_requests() {
        assert_eq!(
            parse("POST / HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap_err(),
            ParseError::Method
        );
        assert!(matches!(
            parse("GET / HTTP/1.1\r\n\r\n"),
            Err(ParseError::BadRequest(_))
        ));
        assert!(matches!(
            parse("GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n"),
            Err(ParseError::BadRequest(_))
        ));
        assert!(matches!(
            parse("GET / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 5\r\n\r\n"),
            Err(ParseError::BadRequest(_))
        ));
        let long = format!(
            "GET /{} HTTP/1.1\r\nHost: localhost\r\n\r\n",
            "a".repeat(3000)
        );
        assert_eq!(parse(&long).unwrap_err(), ParseError::UriTooLong);
        let huge = format!(
            "GET / HTTP/1.1\r\nHost: localhost\r\nX: {}\r\n\r\n",
            "a".repeat(20_000)
        );
        assert_eq!(parse(&huge).unwrap_err(), ParseError::TooLarge);
        assert_eq!(
            parse("GET / HTTP/1.1\r\nHost: x").unwrap_err(),
            ParseError::Closed
        );
    }

    /// A client that sends a byte and then nothing: cut off at the
    /// deadline, not after a full read timeout (or never).
    #[test]
    fn a_trickling_client_is_cut_off_at_the_deadline() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut c = TcpStream::connect(addr).unwrap();
            let _ = c.write_all(b"G");
            std::thread::sleep(Duration::from_secs(3));
        });
        let (mut s, _) = listener.accept().unwrap();
        let started = Instant::now();
        let r = read_request(&mut s, started + Duration::from_millis(600));
        assert_eq!(r.unwrap_err(), ParseError::Closed);
        assert!(
            started.elapsed() < Duration::from_millis(1500),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn host_and_origin_checks() {
        for ok in [
            "127.0.0.1:7410",
            "localhost:7410",
            "LOCALHOST:7410",
            "[::1]:7410",
            "localhost",
        ] {
            assert!(host_allowed(ok, 7410), "{ok}");
        }
        for bad in [
            "127.0.0.1:7411",
            "evil.com:7410",
            "127.0.0.1.evil.com:7410",
            "localhost.:7410",
            "",
        ] {
            assert!(!host_allowed(bad, 7410), "{bad}");
        }
        assert!(origin_allowed(None, 7410));
        // Fetch Metadata: the page itself and the person, never another
        // site's page (except a plain link to the dashboard's page).
        for ok in [None, Some("same-origin"), Some("none"), Some("NONE")] {
            assert!(fetch_site_allowed(ok, None, "/api/runs"), "{ok:?}");
        }
        for bad in ["cross-site", "same-site"] {
            assert!(!fetch_site_allowed(Some(bad), Some("no-cors"), "/api/runs"));
            assert!(!fetch_site_allowed(
                Some(bad),
                Some("navigate"),
                "/api/runs/x/raw"
            ));
            assert!(fetch_site_allowed(Some(bad), Some("navigate"), "/"));
            assert!(!fetch_site_allowed(Some(bad), Some("no-cors"), "/"));
        }
        assert!(origin_allowed(Some("http://127.0.0.1:7410"), 7410));
        assert!(!origin_allowed(Some("http://evil.com"), 7410));
    }

    #[test]
    fn responses_carry_security_headers() {
        let mut out = Vec::new();
        Response::text(200, "hi").write_to(&mut out, true).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(text.contains("Content-Length: 2\r\n") && text.ends_with("\r\n\r\n"));
        assert!(text.contains("Content-Security-Policy: default-src 'none'"));
        assert!(text.contains("X-Frame-Options: DENY"));
    }
}
