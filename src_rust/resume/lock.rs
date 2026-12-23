//! A lock that keeps two resumes of the same run apart.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};

use crate::history;

/// Keeps two resumes of the same run apart (`<id>.resume.lock`, holding
/// the pid; a lock left by a dead process is taken over).
pub(crate) struct Lock(PathBuf);

impl Lock {
    pub(crate) fn take(home: &Path, id: &str, what: &str) -> Result<Lock> {
        let dir = history::runs_dir(home);
        // The run may be recorded elsewhere (an older history folder), or
        // history may be off: the lock still needs its folder.
        history::create_private_dir(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let path = dir.join(format!("{id}.resume.lock"));
        let me = std::process::id();
        for _ in 0..3 {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => {
                    use std::io::Write;
                    let _ = write!(f, "{me}");
                    return Ok(Lock(path));
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    let pid = holder(&path);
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
                    take_over(&path, pid);
                }
                Err(e) => {
                    return Err(e)
                        .with_context(|| format!("could not lock {what} {id} for resuming"))
                }
            }
        }
        bail!("could not lock {what} {id} for resuming")
    }
}

/// The pid a lock file holds.
fn holder(path: &Path) -> Option<u32> {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| t.trim().parse::<u32>().ok())
}

/// Remove a lock left by process `dead`, unless another resume took it
/// over in the meantime. The file is first moved aside (only one resume
/// can move it), so a lock another resume has just written is never
/// deleted: if the moved file isn't the dead one, it is put back.
fn take_over(path: &Path, dead: Option<u32>) {
    let aside = path.with_extension(format!("lock.{}.stale", std::process::id()));
    if fs::rename(path, &aside).is_err() {
        return; // gone already: another resume is taking it over
    }
    if holder(&aside) != dead {
        // A live lock: back where it was (never over a newer one).
        let _ = fs::hard_link(&aside, path);
    }
    let _ = fs::remove_file(&aside);
}

/// Locks left behind by resumes that died (`<id>.resume.lock` whose
/// process is gone, a minute or more old) and files a takeover moved aside
/// (`….resume.lock.<pid>.stale`, an hour or more old).
pub(crate) fn prune(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let age = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .unwrap_or_default();
        let dead_lock = name.ends_with(".resume.lock")
            && age >= Duration::from_secs(60)
            && holder(&path).is_none_or(|pid| !crate::dashboard::background::alive(pid));
        let moved_aside = name.contains(".resume.lock.")
            && name.ends_with(".stale")
            && age >= Duration::from_secs(3600);
        if dead_lock || moved_aside {
            let _ = fs::remove_file(&path);
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // Only our own lock: never one another resume took over.
        if holder(&self.0) == Some(std::process::id()) {
            let _ = fs::remove_file(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("auto-lock-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        root
    }

    #[test]
    fn a_lock_is_taken_where_no_history_folder_exists_yet() {
        let root = home("nofolder");
        let lock = Lock::take(&root, "r1", "run").unwrap();
        let file = history::runs_dir(&root).join("r1.resume.lock");
        assert_eq!(holder(&file), Some(std::process::id()));
        // A second resume of the same run (this process is alive) waits.
        let err = Lock::take(&root, "r1", "run").err().unwrap();
        assert!(
            format!("{err}").contains("being resumed right now"),
            "{err}"
        );
        drop(lock);
        assert!(!file.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_lock_left_by_a_dead_process_is_taken_over() {
        let root = home("stale");
        let dir = history::runs_dir(&root);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("r2.resume.lock");
        fs::write(&file, (u32::MAX - 1).to_string()).unwrap();
        let lock = Lock::take(&root, "r2", "run").unwrap();
        assert_eq!(holder(&file), Some(std::process::id()));
        // Its drop leaves alone a lock that isn't its own.
        fs::write(&file, "1").unwrap();
        drop(lock);
        assert!(file.exists());
        let _ = fs::remove_dir_all(&root);
    }
}
