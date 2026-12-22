//! The dashboard in the background: a detached `auto dashboard` process
//! that keeps serving after the terminal or `auto ui` closes — for at most
//! [`LIFETIME`] (4 hours), or until it is stopped with
//! `auto dashboard --stop` or from `auto ui`.
//!
//! Its details are kept in `<home>/runs/dashboard.pid`. That file is only a
//! hint: a dashboard counts as running when its port answers as *this*
//! home's dashboard with the recorded process id. Stopping it checks that
//! too, so a stale file can never make auto stop an unrelated process.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::{accept_loop, bind, health_of, url, Bound, State};
use crate::config::Workspace;
use crate::history;

/// How long a background dashboard serves before it stops by itself.
pub const LIFETIME: Duration = Duration::from_secs(4 * 60 * 60);
const STATE_FILE: &str = "dashboard.pid";

/// [`LIFETIME`]; debug builds can shorten it for testing with
/// `AUTO_TEST_DASHBOARD_SECS` (release builds ignore it).
fn lifetime() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(secs) = std::env::var("AUTO_TEST_DASHBOARD_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        return Duration::from_secs(secs);
    }
    LIFETIME
}
/// Exit status of a background dashboard that found one already serving.
const EXIT_ALREADY_RUNNING: i32 = 3;

/// A background dashboard, as it recorded itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub pid: u32,
    pub port: u16,
    pub url: String,
    /// Unix milliseconds.
    pub started_at: u64,
    pub stops_at: u64,
}

impl Info {
    /// "3h 12m" until it stops by itself.
    pub fn remaining(&self) -> String {
        let ms = self.stops_at.saturating_sub(history::now_ms());
        let mins = ms.div_ceil(60_000);
        match (mins / 60, mins % 60) {
            (0, m) => format!("{m}m"),
            (h, 0) => format!("{h}h"),
            (h, m) => format!("{h}h {m}m"),
        }
    }
}

fn state_path(home: &Path) -> PathBuf {
    history::runs_dir(home).join(STATE_FILE)
}

/// What the state file says, without checking the network (cheap enough
/// to call while drawing the UI). `None` once its time is up.
pub fn recorded(home: &Path) -> Option<Info> {
    let text = fs::read_to_string(state_path(home)).ok()?;
    let info: Info = serde_json::from_str(&text).ok()?;
    (info.stops_at > history::now_ms()).then_some(info)
}

/// Is process `pid` still alive? (Cheap; for the UI's header chip. On
/// Windows, without a cheap check, assume yes — `running()` verifies.)
pub fn alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Ok(pid) = libc::pid_t::try_from(pid) else {
            return false;
        };
        // SAFETY: signal 0 only checks that the process exists.
        let rc = unsafe { libc::kill(pid, 0) };
        rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(windows)]
    {
        win::alive(pid)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        true
    }
}

/// Process liveness on Windows, straight from kernel32 (no extra crate).
#[cfg(windows)]
mod win {
    type Handle = *mut core::ffi::c_void;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    pub fn alive(pid: u32) -> bool {
        // SAFETY: plain Win32 calls; the handle is checked and closed.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return false;
            }
            let mut code = 0u32;
            let ok = GetExitCodeProcess(h, &mut code) != 0;
            CloseHandle(h);
            ok && code == STILL_ACTIVE
        }
    }
}

/// Remove the state file when nothing answers as its dashboard (it was
/// killed, or the computer restarted).
pub fn forget_stale(home: &Path) {
    if running(home).is_none() {
        if let Some(stale) = recorded(home) {
            forget(&state_path(home), stale.pid);
        }
    }
}

/// The background dashboard for `home`, if one is really serving: its port
/// answers as this home's dashboard, with the recorded process id.
pub fn running(home: &Path) -> Option<Info> {
    let info = recorded(home)?;
    let health = health_of(info.port)?;
    let same =
        super::same_history(&health, home) && health["pid"].as_u64() == Some(u64::from(info.pid));
    same.then_some(info)
}

/// What `auto dashboard` was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// No flag: ask in a terminal; serve in the foreground otherwise.
    Ask,
    Background,
    Foreground,
    Stop,
    Status,
    /// `--serve-background`: this process *is* the background dashboard.
    Child,
}

/// `auto dashboard [--background | --foreground | --stop | --status]`.
pub fn command(ws: &Workspace, how: How, port: Option<u16>, open: bool) -> Result<()> {
    use crate::term;
    let report_running = |info: &Info| {
        term::success(&format!(
            "the dashboard is running in the background at {} — it stops by itself in {}",
            info.url,
            info.remaining()
        ));
        term::dim("stop it sooner with `auto dashboard --stop` (or from `auto ui`)");
    };
    match how {
        How::Child => serve(ws, port),
        How::Stop => {
            match stop(&ws.home)? {
                Some(info) => {
                    term::success(&format!("stopped the background dashboard at {}", info.url))
                }
                None => term::dim("no background dashboard is running for this auto home"),
            }
            Ok(())
        }
        How::Status => {
            match running(&ws.home) {
                Some(info) => report_running(&info),
                None => term::dim("no background dashboard is running for this auto home"),
            }
            Ok(())
        }
        _ if running(&ws.home).is_some() => {
            // Already serving in the background: just point at it.
            let info = running(&ws.home).context("the background dashboard just stopped")?;
            report_running(&info);
            if open {
                let _ = super::open_browser(&info.url);
            }
            Ok(())
        }
        How::Background => start_and_report(ws, port, open, report_running),
        How::Foreground => super::serve(ws, port, open),
        How::Ask => {
            if ask_background() {
                start_and_report(ws, port, open, report_running)
            } else {
                super::serve(ws, port, open)
            }
        }
    }
}

fn start_and_report(
    ws: &Workspace,
    port: Option<u16>,
    open: bool,
    report: impl Fn(&Info),
) -> Result<()> {
    let info = start(ws, port)?;
    report(&info);
    if open {
        if let Err(e) = super::open_browser(&info.url) {
            crate::term::warn(&format!("{e:#} — open {} in your browser", info.url));
        }
    }
    Ok(())
}

/// In a terminal, ask whether to run in the background (default: no).
/// Scripts and pipes are never asked: they get the foreground server.
fn ask_background() -> bool {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return false;
    }
    print!(
        "Run the dashboard in the background? It keeps serving for up to 4 hours, even after you \
         close this terminal (stop it with `auto dashboard --stop`). [y/N] "
    );
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().lock().read_line(&mut answer);
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

/// Start a background dashboard for this home (or return the running one).
pub fn start(ws: &Workspace, port: Option<u16>) -> Result<Info> {
    if let Some(info) = running(&ws.home) {
        return Ok(info);
    }
    let exe = std::env::current_exe().context("finding the auto executable")?;
    let mut cmd = Command::new(exe);
    cmd.arg("--home")
        .arg(&ws.home)
        .args(["dashboard", "--serve-background"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(p) = port {
        cmd.args(["--port", &p.to_string()]);
    }
    detach(&mut cmd);
    let mut child = cmd.spawn().context("starting the background dashboard")?;

    // Wait for it to bind and record itself.
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(info) = running(&ws.home).filter(|i| i.pid == child.id()) {
            // Reap it when it ends, so a long-lived `auto ui` doesn't keep a
            // zombie around.
            thread::spawn(move || {
                let _ = child.wait();
            });
            return Ok(info);
        }
        if let Ok(Some(status)) = child.try_wait() {
            if status.code() == Some(EXIT_ALREADY_RUNNING) {
                // Another start won the race: use its dashboard if it's a
                // background one that is just recording itself.
                let settle = Instant::now() + Duration::from_secs(3);
                while Instant::now() < settle {
                    if let Some(info) = running(&ws.home) {
                        return Ok(info);
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                bail!("a dashboard for this home is already open in another window — use that one, or close it first");
            }
            bail!("the background dashboard stopped right away ({status})");
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            bail!("the background dashboard did not start in time");
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Run as the background dashboard (`auto dashboard --serve-background`,
/// started by [`start`]): record ourselves, serve, and stop after
/// [`LIFETIME`].
pub fn serve(ws: &Workspace, port: Option<u16>) -> Result<()> {
    let (listener, port) = match bind(&ws.home, port)? {
        Bound::Listener(listener, port) => (listener, port),
        Bound::Existing(_) => std::process::exit(EXIT_ALREADY_RUNNING),
    };
    let started_at = history::now_ms();
    let info = Info {
        pid: std::process::id(),
        port,
        url: url(port),
        started_at,
        stops_at: started_at + lifetime().as_millis() as u64,
    };
    let path = state_path(&ws.home);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    fs::write(&path, serde_json::to_string_pretty(&info)? + "\n")
        .with_context(|| format!("writing {}", path.display()))?;

    // Time's up: tidy up and exit (the accept loop never returns).
    let pid = info.pid;
    let file = path.clone();
    // Time's up: tidy up and exit (the accept loop never returns). Watch
    // the wall clock rather than sleeping for the whole lifetime: a sleep
    // doesn't advance while a laptop is suspended.
    let stops_at = info.stops_at;
    thread::spawn(move || {
        while history::now_ms() < stops_at {
            let left = stops_at - history::now_ms();
            thread::sleep(Duration::from_millis(left.clamp(10, 30_000)));
        }
        forget(&file, pid);
        std::process::exit(0);
    });
    let mut state = State::new(ws.home.clone(), port);
    state.stops_at = Some(info.stops_at);
    accept_loop(listener, Arc::new(state));
    Ok(())
}

/// Stop this home's background dashboard. Returns what was stopped, or
/// `None` when none was running.
pub fn stop(home: &Path) -> Result<Option<Info>> {
    let Some(info) = running(home) else {
        // Nothing answers as ours: a leftover file only.
        if let Some(stale) = recorded(home) {
            forget(&state_path(home), stale.pid);
        }
        return Ok(None);
    };
    terminate(info.pid)?;
    let deadline = Instant::now() + Duration::from_secs(3);
    while health_of(info.port).is_some() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(100));
    }
    if health_of(info.port).is_some() {
        bail!(
            "the background dashboard (process {}) did not stop",
            info.pid
        );
    }
    forget(&state_path(home), info.pid);
    Ok(Some(info))
}

/// Remove the state file if it still describes process `pid`.
fn forget(path: &Path, pid: u32) {
    let ours = fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<Info>(&t).ok())
        .is_some_and(|i| i.pid == pid);
    if ours {
        let _ = fs::remove_file(path);
    }
}

/// Detach the child from this terminal / console so it outlives it and
/// doesn't receive its Ctrl+C or hang-up.
pub(crate) fn detach(cmd: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid() is async-signal-safe and touches no memory of
        // the parent; it only gives the child its own session.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
}

/// Ask process `pid` to stop.
fn terminate(pid: u32) -> Result<()> {
    #[cfg(unix)]
    {
        let pid = libc::pid_t::try_from(pid).context("invalid process id")?;
        // SAFETY: plain syscall; `pid` was verified (via the dashboard's
        // health check) to be this home's background dashboard.
        if unsafe { libc::kill(pid, libc::SIGTERM) } != 0 {
            bail!(
                "could not stop process {pid}: {}",
                std::io::Error::last_os_error()
            );
        }
    }
    #[cfg(windows)]
    {
        let status = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .context("running taskkill")?;
        if !status.success() {
            bail!("could not stop process {pid}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaining_time_reads_naturally() {
        let now = history::now_ms();
        let at = |mins: u64| Info {
            pid: 1,
            port: 1,
            url: String::new(),
            started_at: now,
            stops_at: now + mins * 60_000,
        };
        assert_eq!(at(240).remaining(), "4h");
        assert_eq!(at(192).remaining(), "3h 12m");
        assert_eq!(at(5).remaining(), "5m");
    }

    #[test]
    fn an_expired_or_stale_record_is_not_running() {
        let home = std::env::temp_dir().join(format!("auto-bgdash-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(history::runs_dir(&home)).unwrap();
        let now = history::now_ms();
        let write = |info: &Info| {
            fs::write(state_path(&home), serde_json::to_string(info).unwrap()).unwrap()
        };
        // Expired.
        write(&Info {
            pid: 1,
            port: 9,
            url: url(9),
            started_at: now - 10,
            stops_at: now - 1,
        });
        assert!(recorded(&home).is_none());
        // Not expired, but nothing answers on its port: not running, and
        // stop() only removes the leftover file (it never signals pid 1).
        write(&Info {
            pid: 1,
            port: 9,
            url: url(9),
            started_at: now,
            stops_at: now + 60_000,
        });
        assert!(recorded(&home).is_some());
        assert!(running(&home).is_none());
        assert_eq!(stop(&home).unwrap(), None);
        assert!(!state_path(&home).exists());
    }
}
