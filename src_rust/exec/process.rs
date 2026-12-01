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
    Stream,
    /// Collected for parsing and reports.
    Capture,
}

/// What happened when a process ran.
#[derive(Debug, Clone, Default)]
pub struct ProcessResult {
    pub exit_code: Option<i32>,
    pub success: bool,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
    pub duration: Duration,
}

/// Run an agent invocation with `executable` in `workdir`.
pub fn run(
    executable: &Path,
    inv: &Invocation,
    workdir: &Path,
    env: &[(&str, String)],
    output: Output,
    timeout: Option<Duration>,
) -> Result<ProcessResult> {
    let mut cmd = Command::new(executable);
    cmd.args(&inv.args).current_dir(workdir);
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.stdin(if inv.stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    spawn_and_wait(cmd, inv.stdin.clone(), output, timeout)
        .with_context(|| format!("launching {}", executable.display()))
}

/// Run a shell command (a `--check`) in `workdir`, capturing its output.
pub fn run_shell(
    command: &str,
    workdir: &Path,
    env: &[(&str, String)],
    timeout: Option<Duration>,
) -> Result<ProcessResult> {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", command]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", command]);
        c
    };
    cmd.current_dir(workdir).stdin(Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    spawn_and_wait(cmd, None, Output::Capture, timeout)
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
) -> Result<ProcessResult> {
    let capture = output == Output::Capture;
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
    let out_reader = child.stdout.take().map(Reader::start);
    let err_reader = child.stderr.take().map(Reader::start);

    let (status, timed_out) = wait(&mut child, timeout, capture)?;
    if let Some(w) = writer {
        if w.is_finished() || !timed_out {
            let _ = w.join();
        }
    }
    let deadline = Instant::now() + DRAIN_GRACE;
    let collect = |r: Option<Reader>| r.map(|r| r.finish(deadline)).unwrap_or_default();
    Ok(ProcessResult {
        exit_code: status.and_then(|s| s.code()),
        success: !timed_out && status.is_some_and(|s| s.success()),
        timed_out,
        stdout: collect(out_reader),
        stderr: collect(err_reader),
        duration: started.elapsed(),
    })
}

/// Reads a pipe on a thread into a shared buffer, so the output collected
/// so far can be taken even if the pipe never closes.
struct Reader {
    buf: Arc<Mutex<Vec<u8>>>,
    handle: thread::JoinHandle<()>,
}

impl Reader {
    fn start<R: Read + Send + 'static>(mut pipe: R) -> Reader {
        let buf = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&buf);
        let handle = thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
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

/// Wait for the child, stopping it (and, when it has its own process
/// group, everything it started) when the timeout passes.
fn wait(
    child: &mut Child,
    timeout: Option<Duration>,
    own_group: bool,
) -> Result<(Option<std::process::ExitStatus>, bool)> {
    let Some(limit) = timeout else {
        return Ok((Some(child.wait()?), false));
    };
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok((Some(status), false));
        }
        if started.elapsed() >= limit {
            kill_tree(child, own_group);
            let _ = child.wait();
            return Ok((None, true));
        }
        thread::sleep(Duration::from_millis(50));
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
