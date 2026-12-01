//! Running one child process: feed stdin, stream or capture output, and
//! enforce an optional timeout. Also runs `--check` commands via the shell.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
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

fn spawn_and_wait(
    mut cmd: Command,
    stdin: Option<String>,
    output: Output,
    timeout: Option<Duration>,
) -> Result<ProcessResult> {
    if output == Output::Capture {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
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
    let out_reader = child.stdout.take().map(reader);
    let err_reader = child.stderr.take().map(reader);

    let (status, timed_out) = wait(&mut child, timeout)?;
    if let Some(w) = writer {
        let _ = w.join();
    }
    let collect =
        |h: Option<thread::JoinHandle<String>>| h.and_then(|h| h.join().ok()).unwrap_or_default();
    Ok(ProcessResult {
        exit_code: status.and_then(|s| s.code()),
        success: !timed_out && status.is_some_and(|s| s.success()),
        timed_out,
        stdout: collect(out_reader),
        stderr: collect(err_reader),
        duration: started.elapsed(),
    })
}

fn reader<R: Read + Send + 'static>(mut pipe: R) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    })
}

/// Wait for the child, killing it when the timeout passes.
fn wait(
    child: &mut Child,
    timeout: Option<Duration>,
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
            let _ = child.kill();
            let _ = child.wait();
            return Ok((None, true));
        }
        thread::sleep(Duration::from_millis(50));
    }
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
    fn kills_on_timeout() {
        let r = run_shell(
            "sleep 5",
            Path::new("."),
            &[],
            Some(Duration::from_millis(200)),
        )
        .unwrap();
        assert!(r.timed_out && !r.success);
        assert!(r.duration < Duration::from_secs(3));
    }
}
