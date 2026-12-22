//! Running one child process: feed stdin, stream or capture output, and
//! enforce an optional timeout. Also runs `--check` commands via the shell.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use crate::brands::Invocation;

/// How the child's stdout/stderr are handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// Attached to the terminal (live output, nothing recorded).
    #[allow(dead_code)] // kept for callers that must not touch the output
    Stream,
    /// Shown live *and* recorded: stdout is copied to the terminal as it
    /// arrives (stderr stays attached), so a single run still streams while
    /// auto can read the agent's final message.
    Tee,
    /// Collected for parsing and reports.
    Capture,
}

/// What happened when a process ran.
#[derive(Debug, Clone, Default)]
pub struct ProcessResult {
    pub exit_code: Option<i32>,
    pub success: bool,
    pub timed_out: bool,
    /// Stopped on request (a hard note), not because it failed.
    pub stopped: bool,
    /// The signal that ended the process, if one did (Unix).
    pub signal: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub duration: Duration,
}

/// Asked about every [`STOP_EVERY`] while an agent runs; `true` stops it
/// (SIGINT, then a kill after [`STOP_GRACE`]). It must be cheap.
pub type StopCheck<'a> = &'a (dyn Fn() -> bool + Sync);

/// How often a [`StopCheck`] is asked.
const STOP_EVERY: Duration = Duration::from_millis(300);
/// How long a stopped agent gets to exit on its own before it is killed.
#[cfg(unix)]
const STOP_GRACE: Duration = Duration::from_secs(3);

/// Run an agent invocation with `executable` in `workdir`.
pub fn run(
    executable: &Path,
    inv: &Invocation,
    workdir: &Path,
    env: &[(String, String)],
    output: Output,
    timeout: Option<Duration>,
) -> Result<ProcessResult> {
    run_stoppable(executable, inv, workdir, env, output, timeout, None)
}

/// [`run`], stopping the agent early when `stop` says so.
pub fn run_stoppable(
    executable: &Path,
    inv: &Invocation,
    workdir: &Path,
    env: &[(String, String)],
    output: Output,
    timeout: Option<Duration>,
    stop: Option<StopCheck>,
) -> Result<ProcessResult> {
    let mut cmd = Command::new(executable);
    cmd.args(&inv.args).current_dir(workdir);
    for (k, v) in inv.env.iter().chain(env) {
        cmd.env(k, v);
    }
    cmd.stdin(if inv.stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    spawn_and_wait(cmd, inv.stdin.clone(), output, timeout, stop)
        .with_context(|| format!("launching {}", executable.display()))
}

/// Run a shell command (a `--check`) in `workdir`, capturing its output.
pub fn run_shell(
    command: &str,
    workdir: &Path,
    env: &[(String, String)],
    timeout: Option<Duration>,
) -> Result<ProcessResult> {
    shell(command, workdir, env, timeout, None)
}

/// [`run_shell`], stopped (with everything it started) as soon as `stop`
/// says so: a timer's `--if`/`--until` command when the timer is stopped.
pub fn run_shell_until(
    command: &str,
    workdir: &Path,
    env: &[(String, String)],
    timeout: Option<Duration>,
    stop: StopCheck,
) -> Result<ProcessResult> {
    shell(command, workdir, env, timeout, Some(stop))
}

fn shell(
    command: &str,
    workdir: &Path,
    env: &[(String, String)],
    timeout: Option<Duration>,
    stop: Option<StopCheck>,
) -> Result<ProcessResult> {
    #[cfg(windows)]
    let mut cmd = {
        // cmd.exe has its own quoting rules: pass the command line verbatim
        // so `npx eslint "src/**/*.js"` keeps its quotes.
        use std::os::windows::process::CommandExt;
        // With /S, cmd strips exactly the outer quotes we add, so a command
        // that itself starts with a quote ("C:\Program Files\…") survives.
        let mut c = Command::new("cmd");
        c.args(["/S", "/C"]).raw_arg(format!("\"{command}\""));
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", command]);
        c
    };
    cmd.current_dir(workdir).stdin(Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    spawn_and_wait(cmd, None, Output::Capture, timeout, stop)
        .with_context(|| format!("running check `{command}`"))
}

/// After the child exits, how long to keep reading output still held open
/// by a stray grandchild (e.g. a background helper the agent started).
const DRAIN_GRACE: Duration = Duration::from_secs(5);

fn spawn_and_wait(
    mut cmd: Command,
    stdin: Option<String>,
    output: Output,
    timeout: Option<Duration>,
    stop: Option<StopCheck>,
) -> Result<ProcessResult> {
    let capture = output == Output::Capture;
    if output == Output::Tee {
        cmd.stdout(Stdio::piped());
    }
    if capture {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        // Captured runs have no terminal to share, so give the agent its own
        // process group: a timeout can then stop the agent *and* everything
        // it started. (Streamed runs stay in the terminal's group so Ctrl+C
        // and terminal handling keep working.)
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
    }
    let started = Instant::now();
    let mut child = cmd.spawn()?;
    // Captured agents live in their own process group, out of reach of the
    // terminal's Ctrl+C — so auto tracks them and stops them itself.
    let _guard = capture.then(|| groups::Guard::register(child.id()));

    // Feed stdin from a thread: a large prompt must not block while the
    // child is busy writing output we have not read yet.
    let writer = stdin.and_then(|text| {
        child.stdin.take().map(|mut pipe| {
            thread::spawn(move || {
                // A CLI that exits early closes the pipe; its exit status
                // tells the real story, so a broken pipe is not an error.
                let _ = pipe.write_all(text.as_bytes());
            })
        })
    });
    let tee = output == Output::Tee;
    let out_reader = child.stdout.take().map(|p| Reader::start(p, tee));
    let err_reader = child.stderr.take().map(|p| Reader::start(p, false));

    let Waited {
        status,
        timed_out,
        stopped,
    } = wait(&mut child, timeout, capture, stop)?;
    if let Some(w) = writer {
        if w.is_finished() || !(timed_out || stopped) {
            let _ = w.join();
        }
    }
    let deadline = Instant::now() + DRAIN_GRACE;
    let collect = |r: Option<Reader>| r.map(|r| r.finish(deadline)).unwrap_or_default();
    Ok(ProcessResult {
        exit_code: status.and_then(|s| s.code()),
        success: !timed_out && !stopped && status.is_some_and(|s| s.success()),
        timed_out,
        stopped,
        signal: status.and_then(signal_of),
        stdout: collect(out_reader),
        stderr: collect(err_reader),
        duration: started.elapsed(),
    })
}

/// The signal that ended a process (Unix only).
fn signal_of(status: std::process::ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        status.signal()
    }
    #[cfg(not(unix))]
    {
        let _ = status;
        None
    }
}

/// Why a process ended by `signal` stopped, in words.
pub fn signal_reason(signal: Option<i32>) -> String {
    let name = match signal {
        Some(1) => " (SIGHUP: the terminal closed)",
        Some(2) => " (SIGINT: interrupted, e.g. Ctrl+C)",
        Some(6) => " (SIGABRT: the program aborted)",
        Some(9) => " (SIGKILL: killed, e.g. out of memory or by another program)",
        Some(11) => " (SIGSEGV: the program crashed)",
        Some(15) => " (SIGTERM: asked to stop)",
        _ => "",
    };
    match signal {
        Some(n) => format!("terminated by signal {n}{name}"),
        None => "terminated by a signal".into(),
    }
}

/// Reads a pipe on a thread into a shared buffer, so the output collected
/// so far can be taken even if the pipe never closes.
struct Reader {
    buf: Arc<Mutex<Vec<u8>>>,
    handle: thread::JoinHandle<()>,
}

impl Reader {
    /// With `forward`, every chunk is also written to our stdout right away.
    fn start<R: Read + Send + 'static>(mut pipe: R, forward: bool) -> Reader {
        let buf = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&buf);
        let handle = thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                if forward {
                    let mut out = std::io::stdout().lock();
                    let _ = out.write_all(&chunk[..n]);
                    let _ = out.flush();
                }
                sink.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .extend_from_slice(&chunk[..n]);
            }
        });
        Reader { buf, handle }
    }

    /// Wait for the pipe to close (until `deadline`), then return the text.
    fn finish(self, deadline: Instant) -> String {
        while !self.handle.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        if self.handle.is_finished() {
            let _ = self.handle.join();
        }
        let bytes = self.buf.lock().unwrap_or_else(|e| e.into_inner());
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// How waiting for a child ended.
struct Waited {
    status: Option<std::process::ExitStatus>,
    timed_out: bool,
    stopped: bool,
}

/// Wait for the child, stopping it (and, when it has its own process
/// group, everything it started) when the timeout passes or `stop` asks.
fn wait(
    child: &mut Child,
    timeout: Option<Duration>,
    own_group: bool,
    stop: Option<StopCheck>,
) -> Result<Waited> {
    let ended = |status, timed_out, stopped| Waited {
        status,
        timed_out,
        stopped,
    };
    if timeout.is_none() && stop.is_none() {
        return Ok(ended(Some(child.wait()?), false, false));
    }
    let started = Instant::now();
    let mut asked = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(ended(Some(status), false, false));
        }
        if timeout.is_some_and(|limit| started.elapsed() >= limit) {
            if own_group {
                kill_tree(child, own_group);
                let _ = child.wait();
            } else {
                // A streamed agent shares auto's process group, so its
                // tools (a build, a test run) can't be killed with it: ask
                // the CLI to stop first, so it ends what it started, and
                // only then kill it.
                let _ = interrupt(child, own_group);
            }
            return Ok(ended(None, true, false));
        }
        if let Some(check) = stop.filter(|_| asked.elapsed() >= STOP_EVERY) {
            asked = Instant::now();
            if check() {
                return Ok(ended(interrupt(child, own_group), false, true));
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Stop the child cleanly: SIGINT (to its whole group when it has one),
/// then a kill if it hasn't exited within [`STOP_GRACE`]. Windows has no
/// SIGINT for another console process, so it is killed right away.
fn interrupt(child: &mut Child, own_group: bool) -> Option<std::process::ExitStatus> {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(child.id()) {
        let target = if own_group { -pid } else { pid };
        // SAFETY: plain FFI call; a negative pid targets the process group.
        unsafe {
            libc::kill(target, libc::SIGINT);
        }
        let deadline = Instant::now() + STOP_GRACE;
        while Instant::now() < deadline {
            if let Ok(Some(status)) = child.try_wait() {
                // Anything it started that is still going goes too.
                kill_tree(child, own_group);
                return Some(status);
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
    kill_tree(child, own_group);
    child.wait().ok()
}

/// Process groups of captured agents, stopped when auto is interrupted.
#[cfg(unix)]
mod groups {
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::sync::Once;

    /// Room for this many concurrent agents (more than any sane `-j`).
    const SLOTS: usize = 256;
    static LIVE: [AtomicI32; SLOTS] = [const { AtomicI32::new(0) }; SLOTS];
    static INSTALL: Once = Once::new();

    /// Registers a process group for the lifetime of the guard.
    pub struct Guard(Option<usize>);

    impl Guard {
        pub fn register(pid: u32) -> Guard {
            INSTALL.call_once(install_handlers);
            let Ok(pid) = i32::try_from(pid) else {
                return Guard(None);
            };
            let slot = LIVE.iter().position(|s| {
                s.compare_exchange(0, pid, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            });
            Guard(slot)
        }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(i) = self.0 {
                LIVE[i].store(0, Ordering::SeqCst);
            }
        }
    }

    /// SIGINT / SIGTERM: kill every live agent group, then die with the
    /// same signal (default action) so the shell sees a normal interrupt.
    /// Only async-signal-safe calls are used (atomics, kill, signal, raise).
    extern "C" fn on_signal(sig: libc::c_int) {
        for slot in &LIVE {
            let pid = slot.load(Ordering::SeqCst);
            if pid > 0 {
                // SAFETY: kill(2) is async-signal-safe; -pid targets the group.
                unsafe {
                    libc::kill(-pid, libc::SIGKILL);
                }
            }
        }
        // SAFETY: restoring the default action and re-raising is the
        // documented way to terminate "by signal" from a handler.
        unsafe {
            libc::signal(sig, libc::SIG_DFL);
            libc::raise(sig);
        }
    }

    fn install_handlers() {
        let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        // SAFETY: installing a handler that only performs async-signal-safe work.
        unsafe {
            libc::signal(libc::SIGINT, handler);
            libc::signal(libc::SIGTERM, handler);
        }
    }
}

/// On Windows, agents share auto's console, so Ctrl+C already reaches them.
#[cfg(not(unix))]
mod groups {
    pub struct Guard;

    impl Guard {
        pub fn register(_pid: u32) -> Guard {
            Guard
        }
    }
}

/// Kill the child and its descendants.
fn kill_tree(child: &mut Child, own_group: bool) {
    #[cfg(unix)]
    if own_group {
        // The child leads its own process group (pgid == pid): signal it all.
        if let Ok(pid) = i32::try_from(child.id()) {
            // SAFETY: plain FFI call; a negative pid targets the process group.
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }
    #[cfg(windows)]
    {
        let _ = own_group;
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

/// The last `max` characters of `text`, for error summaries.
pub fn tail(text: &str, max: usize) -> String {
    let text = text.trim();
    let count = text.chars().count();
    if count <= max {
        text.to_string()
    } else {
        format!("…{}", text.chars().skip(count - max).collect::<String>())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn captures_stdin_roundtrip_and_exit_codes() {
        let inv = Invocation {
            program: "cat".into(),
            args: vec![],
            stdin: Some("hello\nworld".into()),
            env: vec![],
        };
        let r = run(
            Path::new("/bin/cat"),
            &inv,
            Path::new("."),
            &[],
            Output::Capture,
            None,
        )
        .unwrap();
        assert!(r.success);
        assert_eq!(r.stdout, "hello\nworld");

        let r = run_shell("echo oops >&2; exit 3", Path::new("."), &[], None).unwrap();
        assert_eq!(r.exit_code, Some(3));
        assert!(r.stderr.contains("oops"));
    }

    #[test]
    fn tee_shows_and_keeps_stdout() {
        let inv = Invocation {
            program: "cat".into(),
            args: vec![],
            stdin: Some("live and kept".into()),
            env: vec![],
        };
        let r = run(
            Path::new("/bin/cat"),
            &inv,
            Path::new("."),
            &[],
            Output::Tee,
            None,
        )
        .unwrap();
        assert!(r.success);
        assert_eq!(r.stdout, "live and kept");
    }

    #[test]
    fn a_stop_request_interrupts_the_agent_without_a_timeout() {
        let inv = Invocation {
            program: "sh".into(),
            args: vec!["-c".into(), "sleep 20; echo late".into()],
            stdin: None,
            env: vec![],
        };
        let started = Instant::now();
        let asked = Instant::now();
        let stop = move || asked.elapsed() > Duration::from_millis(400);
        let r = run_stoppable(
            Path::new("/bin/sh"),
            &inv,
            Path::new("."),
            &[],
            Output::Capture,
            None,
            Some(&stop),
        )
        .unwrap();
        assert!(r.stopped && !r.success && !r.timed_out);
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "took {:?}",
            started.elapsed()
        );
        assert!(!r.stdout.contains("late"));
    }

    #[test]
    fn kills_on_timeout_including_grandchildren() {
        // Two commands make `sh` fork, so a grandchild (`sleep`) holds the
        // output pipes — the case that used to block until it finished.
        let started = Instant::now();
        let r = run_shell(
            "sleep 5; echo late",
            Path::new("."),
            &[],
            Some(Duration::from_millis(300)),
        )
        .unwrap();
        assert!(r.timed_out && !r.success);
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "took {:?}",
            started.elapsed()
        );
        assert!(!r.stdout.contains("late"));
    }
}
