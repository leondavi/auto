//! The history folder on disk: private folders, atomic writes, and
//! pruning old records (never one still in progress).

use super::*;

/// Create the history folder. Records hold prompts, `--var` values, agent
/// replies and check output, so on Unix a folder auto creates is readable
/// by this user only (`0700`), as is any parent it has to create.
pub(crate) fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

/// Write via a temporary file + rename so readers never see half a file.
/// On Windows the rename can fail while a reader has the file open, so it
/// is retried a few times. On Unix the file is readable by this user only
/// (`0600`), whatever folder it is in.
pub(crate) fn write_atomic<T: Serialize>(path: &Path, value: &T) -> bool {
    write_atomic_with(path, value, false)
}

/// [`write_atomic`]; with `sync`, the data reaches the disk before the
/// rename, so a power cut can't leave an empty file in its place.
pub(super) fn write_atomic_with<T: Serialize>(path: &Path, value: &T, sync: bool) -> bool {
    let Ok(json) = serde_json::to_string(value) else {
        return false;
    };
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&tmp).and_then(|mut f| {
        use std::io::Write;
        f.write_all(json.as_bytes())?;
        if sync {
            f.sync_all()?;
        }
        Ok(())
    });
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
        return false;
    }
    for attempt in 0..5 {
        if fs::rename(&tmp, path).is_ok() {
            return true;
        }
        if attempt < 4 {
            thread::sleep(Duration::from_millis(20));
        }
    }
    let _ = fs::remove_file(&tmp);
    false
}

/// Change a record on disk with no other process changing it in between
/// (marking a run resumed while another process keeps its notes in it
/// must not lose either change). `f` says whether to write. The lock is
/// `<id>.json.edit.tmp`, created only if it doesn't exist; one older than
/// a few seconds belongs to a writer that died and is taken over (and a
/// left-over one is pruned with other temp files). Without the lock after
/// a short wait, the change is made anyway, as before there was one.
pub(crate) fn edit_record(path: &Path, f: impl FnOnce(&mut RunRecord) -> bool) -> bool {
    let lock = path.with_extension("json.edit.tmp");
    let started = std::time::Instant::now();
    let held = loop {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        match options.open(&lock) {
            Ok(_) => break true,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::PermissionDenied
                ) =>
            {
                let stale = fs::metadata(&lock)
                    .and_then(|m| m.modified())
                    .is_ok_and(|t| {
                        SystemTime::now().duration_since(t).unwrap_or_default()
                            > Duration::from_secs(10)
                    });
                if stale {
                    let _ = fs::remove_file(&lock);
                    continue;
                }
                if started.elapsed() > Duration::from_secs(3) {
                    break false;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => break false,
        }
    };
    let done = fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<RunRecord>(&t).ok())
        .is_some_and(|mut record| f(&mut record) && write_atomic(path, &record));
    if held {
        let _ = fs::remove_file(&lock);
    }
    done
}

/// Keep about the newest `KEEP` records (ids sort by time), and clear temp
/// files left behind by crashed writers and locks left by dead resumes.
pub(super) fn prune(dir: &Path) {
    if let Ok(rd) = fs::read_dir(dir) {
        let hour_ago = SystemTime::now() - Duration::from_secs(3600);
        for e in rd.flatten() {
            let p = e.path();
            let stale = e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t < hour_ago);
            if stale && p.extension().is_some_and(|x| x == "tmp") {
                let _ = fs::remove_file(p);
            }
        }
    }
    crate::resume::prune_locks(dir);
    let mut files = record_files(dir);
    if files.len() > KEEP {
        files.sort();
        prune_records(&files, now_ms());
    }
    crate::notes::store::prune(dir);
    // Handover snapshots (`<id>.handover/`) go with their chain record.
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let Some(id) = p
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(SNAPSHOT_SUFFIX))
            else {
                continue;
            };
            if p.is_dir() && !dir.join(format!("{id}.json")).exists() {
                let _ = fs::remove_dir_all(&p);
            }
        }
    }
}

/// Unresumed failed or interrupted runs younger than this outlive [`KEEP`]:
/// `auto resume` can still continue them.
pub(super) const PROTECT_FOR_MS: u64 = 14 * 86_400_000;
/// The most records kept, whatever they are (runs in progress aside).
pub const HARD_CAP: usize = 2 * KEEP;

/// Remove the oldest of `files` (sorted, oldest first) until `KEEP` are
/// left. Kept past that ([`keep_past_limit`]): runs in progress, and runs
/// `auto resume` could still continue — up to [`HARD_CAP`] records, past
/// which the oldest of those go too (never a run in progress). A chain's
/// links go with it.
pub(super) fn prune_records(files: &[PathBuf], now: u64) {
    use std::collections::HashSet;
    let present: HashSet<&Path> = files.iter().map(PathBuf::as_path).collect();
    let mut gone: HashSet<PathBuf> = HashSet::new();
    let remove = |p: &Path, gone: &mut HashSet<PathBuf>| {
        if present.contains(p) && gone.insert(p.to_path_buf()) {
            let _ = fs::remove_file(p);
        }
    };
    // A record's file and its chain links' files.
    let with_links = |path: &Path, head: &pick::RunHead| -> Vec<PathBuf> {
        let dir = path.parent().unwrap_or(Path::new("."));
        std::iter::once(path.to_path_buf())
            .chain(
                head.links
                    .iter()
                    .filter(|id| valid_id(id))
                    .map(|id| dir.join(format!("{id}.json"))),
            )
            .collect()
    };
    let mut kept_chains: HashSet<String> = HashSet::new();
    let mut protected: Vec<(&PathBuf, pick::RunHead)> = Vec::new();
    for path in files {
        if files.len() - gone.len() <= KEEP {
            break;
        }
        if gone.contains(path) {
            continue;
        }
        let Some(head) = pick::read_head(path) else {
            remove(path, &mut gone); // not a record (or unreadable)
            continue;
        };
        if keep_past_limit(&head, now, &kept_chains) {
            if head.kind == "chain" {
                kept_chains.insert(head.id.clone());
            }
            protected.push((path, head));
        } else {
            for p in with_links(path, &head) {
                remove(&p, &mut gone);
            }
        }
    }
    // Past the hard cap even those go, oldest first: never a live run.
    for (path, head) in &protected {
        if files.len() - gone.len() <= HARD_CAP {
            break;
        }
        if gone.contains(*path) || in_progress(head, now) {
            continue;
        }
        for p in with_links(path, head) {
            remove(&p, &mut gone);
        }
    }
}

/// Running: reporting, or quiet while its process is still there (a run
/// suspended with Ctrl+Z, a computer that slept).
pub(super) fn in_progress(h: &pick::RunHead, now: u64) -> bool {
    effective(h.status, h.updated_at, now) == Status::Running
        || (h.status == Some(Status::Running) && pid_alive(h.pid))
}

/// Whether pruning keeps this record past [`KEEP`]: a run in progress, a
/// run `auto resume` could still continue (failed or interrupted, work
/// done, not resumed yet, younger than [`PROTECT_FOR_MS`]), or a link of a
/// chain that is kept.
pub(super) fn keep_past_limit(
    h: &pick::RunHead,
    now: u64,
    kept_chains: &std::collections::HashSet<String>,
) -> bool {
    if in_progress(h, now) {
        return true;
    }
    if let Some(chain) = &h.parent {
        return kept_chains.contains(chain);
    }
    matches!(
        effective(h.status, h.updated_at, now),
        Status::Error | Status::Interrupted
    ) && (h.kind == "flow" || h.kind == "chain")
        && h.resumed_by.is_none()
        && h.worked
        && !h.tags.iter().any(|t| t.starts_with("handover:"))
        && now.saturating_sub(h.started_at) < PROTECT_FOR_MS
}

/// Folder suffix for a chain run's handover snapshots: `<id>.handover`.
pub const SNAPSHOT_SUFFIX: &str = ".handover";

pub(super) fn record_files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "json"))
                .collect()
        })
        .unwrap_or_default()
}
