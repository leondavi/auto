//! Recording one run while it executes: a writer thread coalesces updates
//! and sends a heartbeat, so a dead process shows as interrupted.

use super::*;

// ----- recording -------------------------------------------------------------

/// Mutable recording state, shared with the writer thread.
pub(super) struct Shared {
    record: RunRecord,
    dirty: bool,
    /// Set once `finish`/`fail`/`complete` has written the final state.
    closed: bool,
}

/// Records one run while it executes. Share it by reference across threads.
pub struct Recorder {
    path: PathBuf,
    shared: Arc<Mutex<Shared>>,
    /// Held while a snapshot is taken and written, so two writers (the
    /// writer thread, a finished unit) never share the temporary file or
    /// put an older snapshot over a newer one.
    writing: Arc<Mutex<()>>,
    stop: Mutex<Option<Sender<()>>>,
    writer: Mutex<Option<JoinHandle<()>>>,
}

impl Recorder {
    /// Start recording `record` (id, timestamps and status are filled in).
    /// Returns `None` — silently — when history is off or can't be written.
    pub fn start(home: &Path, mut record: RunRecord) -> Option<Recorder> {
        if !enabled() {
            return None;
        }
        let dir = runs_dir(home);
        create_private_dir(&dir).ok()?;
        let now = now_ms();
        record.id = new_id(now);
        if record.home.is_empty() {
            record.home = home.display().to_string();
        }
        record.started_at = now;
        record.updated_at = now;
        record.status = Some(Status::Running);
        record.pid = Some(std::process::id());
        if record.kind.is_empty() {
            record.kind = "flow".into();
        }
        let path = dir.join(format!("{}.json", record.id));
        if !write_atomic(&path, &record) {
            return None;
        }
        prune(&dir);

        let shared = Arc::new(Mutex::new(Shared {
            record,
            dirty: false,
            closed: false,
        }));
        let writing = Arc::new(Mutex::new(()));
        let (tx, rx) = mpsc::channel::<()>();
        let (thread_shared, thread_path) = (Arc::clone(&shared), path.clone());
        let thread_writing = Arc::clone(&writing);
        let writer = thread::spawn(move || {
            let mut last_write = std::time::Instant::now();
            loop {
                match rx.recv_timeout(WRITE_EVERY) {
                    Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {}
                }
                // Snapshot under the lock, write outside it, so workers
                // reporting progress never wait for the disk.
                let _writing = lock(&thread_writing);
                let snapshot = {
                    let mut s = lock(&thread_shared);
                    if s.closed {
                        break;
                    }
                    if !(s.dirty || last_write.elapsed() >= HEARTBEAT) {
                        continue;
                    }
                    s.record.updated_at = now_ms();
                    s.dirty = false;
                    s.record.clone()
                };
                write_atomic(&thread_path, &snapshot);
                last_write = std::time::Instant::now();
            }
        });
        Some(Recorder {
            path,
            shared,
            writing,
            stop: Mutex::new(Some(tx)),
            writer: Mutex::new(Some(writer)),
        })
    }

    pub fn id(&self) -> String {
        lock(&self.shared).record.id.clone()
    }

    /// Change the record; the writer thread persists it within a second
    /// (a finished unit is written at once).
    fn update(&self, f: impl FnOnce(&mut RunRecord)) {
        let mut s = lock(&self.shared);
        if !s.closed {
            f(&mut s.record);
            s.dirty = true;
        }
    }

    /// Write the record now, if it changed (a finished unit: on disk at
    /// once, so a Ctrl+C right after it doesn't lose work already paid for).
    fn flush(&self) {
        let _writing = lock(&self.writing);
        let snapshot = {
            let mut s = lock(&self.shared);
            if s.closed || !s.dirty {
                return;
            }
            s.record.updated_at = now_ms();
            s.dirty = false;
            s.record.clone()
        };
        write_atomic(&self.path, &snapshot);
    }

    /// Change the live record (written out by the writer thread).
    pub fn edit(&self, f: impl FnOnce(&mut RunRecord)) {
        self.update(f);
    }

    /// Stop the writer thread and write the final state synchronously.
    fn close(&self, f: impl FnOnce(&mut RunRecord)) {
        if let Some(tx) = lock(&self.stop).take() {
            let _ = tx.send(());
        }
        if let Some(handle) = lock(&self.writer).take() {
            let _ = handle.join();
        }
        let _writing = lock(&self.writing);
        let mut s = lock(&self.shared);
        if s.closed {
            return;
        }
        f(&mut s.record);
        // Notes added while it ran: kept with the record, settled.
        if let Some(store) = self
            .path
            .parent()
            .and_then(|dir| crate::notes::store::Store::new(dir, &s.record.id))
            .filter(|store| store.exists())
        {
            s.record.live_notes = store.finish();
        }
        let now = now_ms();
        s.record.updated_at = now;
        s.record.finished_at = Some(now);
        s.record.current.clear();
        s.record
            .units
            .sort_by_key(|u| u.get("index").and_then(Value::as_u64).unwrap_or(u64::MAX));
        s.closed = true;
        // The final state is the one that matters: on disk before we go.
        write_atomic_with(&self.path, &s.record, true);
    }

    /// The live notes the finished run kept (empty while it runs).
    pub fn live_notes(&self) -> Vec<crate::notes::Note> {
        lock(&self.shared).record.live_notes.clone()
    }

    /// Final state of a flow run.
    pub fn finish(&self, report: &Report) {
        self.close(|r| {
            r.status = Some(if report.ok {
                Status::Done
            } else {
                Status::Error
            });
            r.units_total = report.totals.units;
            r.units_done = report.totals.units;
            r.units_ok = report.totals.ok;
            r.usage = report.totals.usage;
            if r.units.len() != report.units.len() {
                // Units weren't all observed (shouldn't happen): use the report.
                r.units = report
                    .units
                    .iter()
                    .enumerate()
                    .map(|(i, u)| with_fields(u, &[("index", Value::from(i))]))
                    .collect();
            }
            // The count *and* why: the summary is all most readers see.
            r.error = report.failure_summary();
        });
    }

    /// Final state from the units already recorded (used by compare). When
    /// `extra` is a comparison, its entries are the source of truth for the
    /// unit counts (an agent that failed to start sent no unit event).
    pub fn complete(&self, ok: bool, error: Option<String>, extra: Option<Value>) {
        self.close(|r| {
            r.status = Some(if ok { Status::Done } else { Status::Error });
            r.error = error;
            if let Some(v) = extra {
                if let Some(entries) = v.get("entries").and_then(Value::as_array) {
                    r.units_total = entries.len();
                    r.units_done = entries.len();
                    r.units_ok = entries
                        .iter()
                        .filter(|e| e["ok"] == Value::Bool(true))
                        .count();
                }
                // The judge's call costs money too: include it in the run.
                if let Some(judge) = v
                    .get("judge_usage")
                    .and_then(|u| serde_json::from_value::<Usage>(u.clone()).ok())
                {
                    r.usage = r.usage.add(judge);
                }
                r.compare = v;
            }
        });
    }

    /// The run could not even start (bad target, unknown prompt, …).
    pub fn fail(&self, error: &str) {
        self.close(|r| {
            r.status = Some(Status::Error);
            r.error = Some(error.to_string());
        });
    }
}

impl Observer for Recorder {
    fn run_ids(&self) -> Option<crate::notes::deliver::RunIds> {
        let s = lock(&self.shared);
        Some(crate::notes::deliver::RunIds {
            id: s.record.id.clone(),
            parent: s.record.parent.clone(),
            link: s.record.link,
            runs_dir: self.path.parent()?.to_path_buf(),
            kind: s.record.kind.clone(),
            tags: s.record.tags.clone(),
        })
    }

    fn planned(&self, units: &[Vec<String>]) {
        self.update(|r| {
            r.units_total = units.len();
            r.planned = units.to_vec();
        });
    }

    fn unit_started(&self, index: usize, label: &str) {
        let live = Live {
            index,
            label: label.to_string(),
            started_at: now_ms(),
            brand: None,
            attempt: 0,
        };
        self.update(|r| r.current.push(live));
    }

    fn attempt_started(&self, index: usize, brand: &str, attempt: u32) {
        self.update(|r| {
            if let Some(live) = r.current.iter_mut().find(|l| l.index == index) {
                live.brand = Some(brand.to_string());
                live.attempt = attempt;
            }
        });
    }

    fn unit_finished(&self, index: usize, _label: &str, unit: &UnitReport) {
        let finished_at = now_ms();
        self.update(|r| {
            let started_at = r
                .current
                .iter()
                .position(|l| l.index == index)
                .map(|i| r.current.remove(i).started_at)
                .unwrap_or(finished_at.saturating_sub(unit.duration_ms));
            r.units_done += 1;
            if unit.ok {
                r.units_ok += 1;
            }
            r.usage = r.usage.add(unit.usage);
            // A comparison has several agents; "the" agent is meaningless.
            if r.brand.is_none() && r.kind != "compare" {
                r.brand = unit.brand.clone();
            }
            r.units.push(with_fields(
                unit,
                &[
                    ("index", Value::from(index)),
                    ("started_at", Value::from(started_at)),
                    ("finished_at", Value::from(finished_at)),
                ],
            ));
        });
        self.flush();
    }
}

impl Drop for Recorder {
    /// Best effort for panics: a run that never reached `finish`/`fail` is
    /// marked interrupted right away instead of after the stale timeout.
    fn drop(&mut self) {
        let closed = lock(&self.shared).closed;
        if !closed {
            self.close(|r| {
                r.status = Some(Status::Interrupted);
                r.error
                    .get_or_insert_with(|| "auto stopped before the run finished".into());
            });
        }
    }
}

pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A serialised value with extra top-level fields.
pub(super) fn with_fields<T: Serialize>(value: &T, fields: &[(&str, Value)]) -> Value {
    let mut v = serde_json::to_value(value).unwrap_or(Value::Null);
    if let Some(map) = v.as_object_mut() {
        for (k, x) in fields {
            map.insert((*k).to_string(), x.clone());
        }
    }
    v
}

pub(super) static SEQ: AtomicUsize = AtomicUsize::new(0);

/// A time-sortable, unique id: `YYYYMMDD-HHMMSS-mmmSSSS-pppp` (UTC date and
/// time, milliseconds + a per-process sequence number, process id in hex).
pub fn new_id(now_ms: u64) -> String {
    let secs = now_ms / 1000;
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (y, m, d) = civil_from_days(days as i64);
    let seq = SEQ.fetch_add(1, Ordering::SeqCst) % 10_000;
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}-{:03}{seq:04}-{:04x}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        now_ms % 1000,
        std::process::id() & 0xffff
    )
}

/// Days since 1970-01-01 → (year, month, day), proleptic Gregorian (UTC).
pub(super) fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}
