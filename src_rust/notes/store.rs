//! The notes file of a run: `<runs_dir>/notes/<run-id>.json`, private to
//! this user (`0600` in a `0700` folder), changed only under a lock and
//! written atomically, so `auto note`, the hooks and the running auto can
//! all change it at once without losing a write.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{bail, Context, Result};

use super::{Note, NotesFile};
use crate::history;

/// The folder (inside the runs folder) that holds notes files.
pub const DIR: &str = "notes";
/// A lock older than this was left by a process that died mid-write.
const STALE_LOCK: Duration = Duration::from_secs(10);

/// One run's notes file.
#[derive(Debug, Clone)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    /// The notes file of run `id` in `runs_dir` (`None` for an id that
    /// isn't a valid run id).
    pub fn new(runs_dir: &Path, id: &str) -> Option<Store> {
        history::valid_id(id).then(|| Store {
            path: runs_dir.join(DIR).join(format!("{id}.json")),
        })
    }

    /// A notes file named directly (the hook gets its path).
    pub fn at(path: PathBuf) -> Store {
        Store { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn exists(&self) -> bool {
        self.path.is_file()
    }

    /// The file as it is now, without the lock (writes are atomic, so a
    /// reader never sees half a file). `None` when it doesn't exist.
    pub fn read(&self) -> Option<NotesFile> {
        let text = fs::read_to_string(&self.path).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Write a new file (the running auto, as the run starts).
    pub fn create(&self, file: &NotesFile) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            history::create_private_dir(dir)
                .with_context(|| format!("creating {}", dir.display()))?;
        }
        let _lock = Lock::take(&self.path, Duration::from_secs(3))?;
        self.write(file)
    }

    /// Change the file under the lock. Fails when it doesn't exist (the run
    /// takes no notes) or the lock can't be had within `wait`.
    pub fn update<R>(&self, wait: Duration, f: impl FnOnce(&mut NotesFile) -> R) -> Result<R> {
        let _lock = Lock::take(&self.path, wait)?;
        let mut file = self
            .read()
            .with_context(|| format!("reading {}", self.path.display()))?;
        let before = file.clone();
        let out = f(&mut file);
        if file != before {
            self.write(&file)?;
        }
        Ok(out)
    }

    /// The run is over: its notes, settled ("not delivered" where they never
    /// reached an agent), and the file removed.
    pub fn finish(&self) -> Vec<Note> {
        let Ok(_lock) = Lock::take(&self.path, Duration::from_secs(3)) else {
            return self
                .read()
                .map(|f| super::settle(f.notes))
                .unwrap_or_default();
        };
        let notes = self.read().map(|f| f.notes).unwrap_or_default();
        let _ = fs::remove_file(&self.path);
        super::settle(notes)
    }

    fn write(&self, file: &NotesFile) -> Result<()> {
        if !history::write_atomic(&self.path, file) {
            bail!("could not write {}", self.path.display());
        }
        Ok(())
    }
}

/// An exclusive lock on a notes file: `<file>.lock`, created only if it
/// doesn't exist (portable, no extra crate). Held for milliseconds; one
/// older than [`STALE_LOCK`] belongs to a process that died and is taken
/// over.
struct Lock(PathBuf);

impl Lock {
    fn take(file: &Path, wait: Duration) -> Result<Lock> {
        let path = file.with_extension("json.lock");
        let started = Instant::now();
        loop {
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            match options.open(&path) {
                Ok(mut f) => {
                    use std::io::Write;
                    let _ = write!(f, "{}", std::process::id());
                    return Ok(Lock(path));
                }
                // Windows: while another writer is deleting its lock file,
                // creating one fails with "access denied" (a pending delete),
                // not "already exists". That is busy too; only if it lasts the
                // whole wait is it a real permissions problem.
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                    if started.elapsed() >= wait {
                        return Err(e).with_context(|| format!("locking {}", file.display()));
                    }
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                    return Err(e).with_context(|| format!("locking {}", file.display()));
                }
                Err(_) => {}
            }
            let stale = fs::metadata(&path)
                .and_then(|m| m.modified())
                .is_ok_and(|t| {
                    SystemTime::now().duration_since(t).unwrap_or_default() > STALE_LOCK
                });
            if stale {
                let _ = fs::remove_file(&path);
                continue;
            }
            if started.elapsed() >= wait {
                bail!("{} is busy; try again", file.display());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Notes files left behind by runs that ended without settling them (a
/// crash, a closed terminal): after an hour, their notes are copied into
/// the run's record (when it has none) and the file is removed.
pub fn prune(runs_dir: &Path) {
    let Ok(entries) = fs::read_dir(runs_dir.join(DIR)) else {
        return;
    };
    let hour_ago = SystemTime::now() - Duration::from_secs(3600);
    for e in entries.flatten() {
        let path = e.path();
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t < hour_ago);
        let Some(id) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".json"))
        else {
            continue;
        };
        if !old || still_running(runs_dir, id) {
            continue;
        }
        let notes = Store::at(path.clone()).finish();
        if !notes.is_empty() {
            let record = runs_dir.join(format!("{id}.json"));
            if record.is_file() {
                keep_in_record(&record, notes);
            }
        }
    }
}

/// Whether run `id` is still running: its record says so and is fresh,
/// or it went quiet while its process is still there (suspended with
/// Ctrl+Z, say): its notes file is still in use.
fn still_running(runs_dir: &Path, id: &str) -> bool {
    let Some(r) = fs::read_to_string(runs_dir.join(format!("{id}.json")))
        .ok()
        .and_then(|t| serde_json::from_str::<history::RunRecord>(&t).ok())
    else {
        return false;
    };
    r.effective_status(history::now_ms()) == history::Status::Running
        || (r.status == Some(history::Status::Running) && r.process_alive())
}

/// Put `notes` into a finished record that has none.
fn keep_in_record(record: &Path, notes: Vec<Note>) {
    // Read and written under the record's lock: a resume marking the run
    // resumed at the same time must not lose its change (or ours).
    history::edit_record(record, |r| {
        let empty = r.live_notes.is_empty();
        if empty {
            r.live_notes = notes;
        }
        empty
    });
}
