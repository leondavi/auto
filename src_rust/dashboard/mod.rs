//! The web dashboard: a tiny std-only HTTP/1.1 server on 127.0.0.1 that
//! serves an embedded single-page app and a read-only JSON API over the run
//! history (`<auto home>/runs`).
//!
//! - `auto dashboard` serves until Ctrl+C; `w` in `auto ui` starts it inside
//!   the UI process (once) and opens the browser.
//! - Either can instead start it in the background ([`background`]): a
//!   detached process that serves for up to 4 hours or until stopped.
//! - Loopback only, Host-header checked (DNS rebinding), GET/HEAD only,
//!   strict CSP, at most [`MAX_CONNECTIONS`] connections with timeouts.
//! - Handlers are panic-free by construction (no `unwrap`, `Result`s
//!   everywhere): a panic would trip the UI's terminal-restoring hook.

mod api;
pub mod background;
mod http;
mod routes;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use crate::config::Workspace;
use crate::history::{self, Index};
use crate::term;
use http::Response;

/// Default port (then 7411–7419, then any free port).
pub const DEFAULT_PORT: u16 = 7410;
const MAX_CONNECTIONS: usize = 32;
/// Short timeouts keep slow or idle clients from holding connection slots
/// (reads: [`http::READ_TIMEOUT`], never past the request's deadline).
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_DEADLINE: Duration = Duration::from_secs(4);

/// Shared server state.
pub struct State {
    pub home: PathBuf,
    pub port: u16,
    pub started_at: u64,
    /// When a background dashboard stops by itself (unix ms).
    pub stops_at: Option<u64>,
    pub index: Mutex<Index>,
    /// Timer records, re-read only when they change.
    pub timers: Mutex<crate::timer::Cache>,
}

impl State {
    pub fn new(home: PathBuf, port: u16) -> State {
        State {
            home,
            port,
            started_at: history::now_ms(),
            stops_at: None,
            index: Mutex::new(Index::default()),
            timers: Mutex::new(crate::timer::Cache::default()),
        }
    }
}

/// URL of the dashboard served by *this* process (started from the UI).
static LOCAL: Mutex<Option<String>> = Mutex::new(None);

pub fn local_url() -> Option<String> {
    LOCAL.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/")
}

/// The result of trying to bind.
enum Bound {
    Listener(TcpListener, u16),
    /// An auto dashboard for the same home is already serving here.
    Existing(String),
}

/// `auto dashboard`: bind (or reuse an existing dashboard), print the URL,
/// open the browser, and serve until Ctrl+C.
pub fn serve(ws: &Workspace, port: Option<u16>, open: bool) -> Result<()> {
    match bind(&ws.home, port)? {
        Bound::Existing(url) => {
            term::success(&format!(
                "the dashboard for this home is already running at {url}"
            ));
            if open {
                let _ = open_browser(&url);
            }
            Ok(())
        }
        Bound::Listener(listener, port) => {
            let url = url(port);
            println!(
                "{} {}  {}",
                term::accent("◆"),
                term::accent("auto dashboard"),
                url
            );
            term::dim(&format!(
                "serving {} · Ctrl+C to stop",
                history::runs_dir(&ws.home).display()
            ));
            if open {
                if let Err(e) = open_browser(&url) {
                    term::warn(&format!("{e:#} — open {url} in your browser"));
                }
            }
            accept_loop(listener, Arc::new(State::new(ws.home.clone(), port)));
            Ok(())
        }
    }
}

/// Start the dashboard inside this process (once) for the UI, or reuse one
/// already serving this home. Never prints (the terminal is in raw mode).
pub fn ensure_started(ws: &Workspace) -> Result<String> {
    let mut local = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(url) = local.as_ref() {
        return Ok(url.clone());
    }
    let url = match bind(&ws.home, None)? {
        Bound::Existing(url) => url,
        Bound::Listener(listener, port) => {
            let state = Arc::new(State::new(ws.home.clone(), port));
            thread::spawn(move || accept_loop(listener, state));
            url(port)
        }
    };
    *local = Some(url.clone());
    Ok(url)
}

/// Bind 127.0.0.1. With an explicit port, use exactly that one; otherwise
/// try the default range, then any free port. A port already serving an
/// auto dashboard for the same home is reused.
fn bind(home: &Path, port: Option<u16>) -> Result<Bound> {
    let candidates: Vec<u16> = match port {
        Some(p) => vec![p],
        None => (DEFAULT_PORT..DEFAULT_PORT + 10).chain([0]).collect(),
    };
    for p in candidates {
        // Something already answering here? Binding 127.0.0.1 could still
        // succeed (SO_REUSEADDR, or a 0.0.0.0 listener) and silently shadow
        // another server — so check first.
        if p != 0 && someone_listens(p) {
            if probe_same_home(p, home) {
                return Ok(Bound::Existing(url(p)));
            }
            if port.is_some() {
                bail!("port {p} is in use by another program — try `auto dashboard --port 0` for any free port");
            }
            continue;
        }
        match TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], p))) {
            Ok(listener) => {
                let port = listener.local_addr().map(|a| a.port()).unwrap_or(p);
                return Ok(Bound::Listener(listener, port));
            }
            Err(_) if p != 0 && probe_same_home(p, home) => return Ok(Bound::Existing(url(p))),
            Err(e) if port.is_some() => {
                bail!("port {p} is in use ({e}) — try `auto dashboard --port 0` for any free port")
            }
            Err(_) => continue,
        }
    }
    bail!("could not bind a port on 127.0.0.1")
}

/// Does anything accept connections on 127.0.0.1:`port`?
fn someone_listens(port: u16) -> bool {
    TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(150),
    )
    .is_ok()
}

/// Is an auto dashboard showing the same run history as `home` already
/// listening on `port`? (All homes of one user share one history, so one
/// dashboard serves them all.)
fn probe_same_home(port: u16, home: &Path) -> bool {
    health_of(port).is_some_and(|v| same_history(&v, home))
}

/// Does a dashboard's `/api/health` answer show `home`'s run history?
fn same_history(health: &serde_json::Value, home: &Path) -> bool {
    health["app"] == "auto"
        && health["history"].as_str() == Some(&history::runs_dir(home).display().to_string())
}

/// The `/api/health` answer of whatever serves 127.0.0.1:`port`, if it
/// answers with JSON.
fn health_of(port: u16) -> Option<serde_json::Value> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let request =
        format!("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut response = String::new();
    let _ = stream.take(64 * 1024).read_to_string(&mut response);
    let body = response.split("\r\n\r\n").nth(1)?;
    serde_json::from_str(body).ok()
}

/// Accept connections forever; one short-lived thread per connection.
fn accept_loop(listener: TcpListener, state: Arc<State>) {
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else {
            // e.g. too many open files: back off briefly, keep serving.
            thread::sleep(Duration::from_millis(50));
            continue;
        };
        if active.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
            let busy = Response::error(503, "busy", "too many connections")
                .with_header("Retry-After", "1");
            let _ = busy.write_to(&mut stream, false);
            continue;
        }
        let guard = ConnectionGuard::new(&active);
        let state = Arc::clone(&state);
        thread::spawn(move || {
            let _guard = guard;
            handle(stream, &state);
        });
    }
}

/// Counts a live connection; the slot is released even if the thread dies.
struct ConnectionGuard(Arc<AtomicUsize>);

impl ConnectionGuard {
    fn new(active: &Arc<AtomicUsize>) -> ConnectionGuard {
        active.fetch_add(1, Ordering::SeqCst);
        ConnectionGuard(Arc::clone(active))
    }
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn handle(mut stream: TcpStream, state: &State) {
    let _ = stream.set_read_timeout(Some(http::READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
    let response = match http::read_request(&mut stream, Instant::now() + REQUEST_DEADLINE) {
        Ok(req) => {
            if let Some(refused) = refuse(&req, state.port) {
                Some((refused, false))
            } else {
                let head_only = req.method == http::Method::Head;
                Some((routes::route(&req, state), head_only))
            }
        }
        Err(e) => e.response().map(|r| (r, false)),
    };
    if let Some((response, head_only)) = response {
        let _ = response.write_to(&mut stream, head_only);
    }
}

/// A 403 for a request this server must not answer, saying why: another
/// host name (DNS rebinding, or an SSH forward to another local port),
/// another page's Origin, or another site's page (Fetch Metadata).
fn refuse(req: &http::Request, port: u16) -> Option<Response> {
    let forbidden = |message: String| Some(Response::error(403, "forbidden", &message));
    if !req
        .header("host")
        .is_some_and(|h| http::host_allowed(h, port))
    {
        return forbidden(format!(
            "invalid Host: open http://127.0.0.1:{port}/ (over SSH, forward the same port on both ends: ssh -L {port}:127.0.0.1:{port} <host>)"
        ));
    }
    if !http::origin_allowed(req.header("origin"), port) {
        return forbidden(format!(
            "invalid Origin: only the dashboard's own page (http://127.0.0.1:{port}/) may ask"
        ));
    }
    if !http::fetch_site_allowed(
        req.header("sec-fetch-site"),
        req.header("sec-fetch-mode"),
        &req.path,
    ) {
        return forbidden(
            "another site's page may not read the dashboard (Sec-Fetch-Site)".to_string(),
        );
    }
    None
}

/// Open `url` in the default browser. On Linux without a display (e.g.
/// over SSH) nothing is opened and a port-forwarding hint is returned.
pub fn open_browser(url: &str) -> Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else if cfg!(windows) {
        let mut c = Command::new("cmd");
        // The empty "" is start's window title; the URL is ours (no metacharacters).
        c.args(["/C", "start", "", url]);
        c
    } else {
        let headless =
            std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none();
        if headless || std::env::var_os("SSH_CONNECTION").is_some() {
            let port = url
                .rsplit(':')
                .next()
                .unwrap_or("7410")
                .trim_end_matches('/');
            bail!("no browser here; from your machine run `ssh -L {port}:127.0.0.1:{port} <this host>`");
        }
        let browser = std::env::var("BROWSER").unwrap_or_else(|_| "xdg-open".into());
        let mut c = Command::new(browser);
        c.arg(url);
        c
    };
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("could not open a browser")?;
    // Reap the launcher so it doesn't linger as a zombie.
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(port: u16, raw: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    /// A real server on an ephemeral port: health, Host check, method check
    /// and same-home detection.
    #[test]
    fn serves_over_tcp() {
        let home = std::env::temp_dir().join(format!("auto-dash-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&home);
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(State::new(home.clone(), port));
        thread::spawn(move || accept_loop(listener, state));

        let ok = request(
            port,
            &format!("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
        );
        assert!(
            ok.starts_with("HTTP/1.1 200") && ok.contains("\"app\":\"auto\""),
            "{ok}"
        );
        let evil = request(
            port,
            &format!("GET /api/runs HTTP/1.1\r\nHost: evil.com:{port}\r\n\r\n"),
        );
        assert!(evil.starts_with("HTTP/1.1 403"), "{evil}");
        // The 403 says how to reach it (the same port on both ends of an
        // SSH forward).
        assert!(
            evil.contains(&format!("ssh -L {port}:127.0.0.1:{port}")),
            "{evil}"
        );
        // Another site's page: refused, even with a good Host and no Origin.
        let blind = request(
            port,
            &format!("GET /api/runs HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nSec-Fetch-Site: cross-site\r\nSec-Fetch-Mode: no-cors\r\n\r\n"),
        );
        assert!(blind.starts_with("HTTP/1.1 403"), "{blind}");
        let own = request(
            port,
            &format!("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nSec-Fetch-Site: same-origin\r\n\r\n"),
        );
        assert!(own.starts_with("HTTP/1.1 200"), "{own}");
        let post = request(
            port,
            &format!("POST /api/runs HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
        );
        assert!(post.starts_with("HTTP/1.1 405"), "{post}");
        assert!(probe_same_home(port, &home));
        assert!(!probe_same_home(port, Path::new("/somewhere/else")));
    }
}
