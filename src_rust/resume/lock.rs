//! A lock that keeps two resumes of the same run apart.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Result};

use crate::history;

/// Keeps two resumes of the same run apart (`<id>.resume.lock`, holding
/// the pid; a lock left by a dead process is taken over).
pub(crate) struct Lock(PathBuf);

impl Lock {
    pub(crate) fn take(home: &Path, id: &str, what: &str) -> Result<Lock> {
        let path = history::runs_dir(home).join(format!("{id}.resume.lock"));
        for _ in 0..2 {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => {
                    use std::io::Write;
                    let _ = write!(f, "{}", std::process::id());
                    return Ok(Lock(path));
                }
                Err(_) => {
                    let pid = fs::read_to_string(&path)
                        .ok()
                        .and_then(|t| t.trim().parse::<u32>().ok());
                    // A lock written a moment ago may not hold its pid yet.
                    let fresh = fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .is_ok_and(|t| t.elapsed().unwrap_or_default() < Duration::from_secs(10));
                    let held = match pid {
                        Some(pid) => crate::dashboard::background::alive(pid),
                        None => fresh,
                    };
                    if held {
                        bail!(
                            "{what} {id} is being resumed right now{} — if that's wrong, delete {}",
                            pid.map(|p| format!(" (process {p})")).unwrap_or_default(),
                            path.display()
                        );
                    }
                    let _ = fs::remove_file(&path); // left by a process that died
                }
            }
        }
        bail!("could not lock {what} {id} for resuming")
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
