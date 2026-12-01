//! Run history: every flow (and compare) run is recorded as
//! `<auto home>/runs/<id>.json` and kept up to date while it runs, so the
//! web dashboard can show what is running, done, failed or interrupted —
//! whether it was started from the CLI, the UI or CI.
//!
//! - Recording never breaks a run: if the folder can't be written, the run
//!   simply goes unrecorded. Set `AUTO_NO_HISTORY=1` to turn it off.
//! - One writer thread per run writes at most once a second, plus a
//!   heartbeat every few seconds. A "running" record whose heartbeat stopped
//!   belongs to a process that died (Ctrl+C, closed terminal, crash) and is
//!   reported as `interrupted` after [`STALE_AFTER_MS`].
//! - [`Index`] caches parsed summaries for the dashboard, re-reading only
//!   files that changed.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::exec::report::{Report, UnitReport};
use crate::exec::Observer;
use crate::usage::Usage;

/// Folder (inside the auto home) holding run records.
pub const RUNS_DIR: &str = "runs";
/// How many records to keep; older ones are pruned.
pub const KEEP: usize = 500;
/// Heartbeat interval while a run is in progress.
const HEARTBEAT: Duration = Duration::from_secs(5);
/// Writes are coalesced to at most one per this interval.
const WRITE_EVERY: Duration = Duration::from_secs(1);
/// A running record silent for this long is considered interrupted.
pub const STALE_AFTER_MS: u64 = 30_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Running,
    Done,
    Error,
    Interrupted,
}

/// Where a run was started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Cli,
    Ui,
}

/// `ui`, `ci` (GitHub Actions or any CI that sets `CI=true`) or `cli`.
/// The environment lookup is injected so it can be tested.
pub fn source_label(origin: Origin, env: impl Fn(&str) -> Option<String>) -> &'static str {
    let is_true = |k: &str| env(k).is_some_and(|v| v.eq_ignore_ascii_case("true"));
    match origin {
        Origin::Ui => "ui",
        Origin::Cli if is_true("GITHUB_ACTIONS") || is_true("CI") => "ci",
        Origin::Cli => "cli",
    }
}

/// History is on unless `AUTO_NO_HISTORY` is set to something other than 0.
pub fn enabled() -> bool {
    std::env::var("AUTO_NO_HISTORY").map_or(true, |v| v.is_empty() || v == "0")
}

/// Options the run was started with (for display and the re-run command).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RunMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autonomy: Option<String>,
    pub each: bool,
    pub jobs: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retries: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fallback: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
    /// The paths exactly as given (patterns, not expanded), for re-running.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
}

/// A unit that is running right now.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Live {
    pub index: usize,
    pub label: String,
    pub started_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    pub attempt: u32,
}

/// One recorded run.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RunRecord {
    pub id: String,
    /// `flow` or `compare`.
    pub kind: String,
    pub flow: String,
    pub description: String,
    pub status: Option<Status>,
    /// `cli`, `ui` or `ci`.
    pub source: String,
    pub started_at: u64,
    pub updated_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<u64>,
    /// The agent that did the work (the first one to finish a unit).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    pub cwd: String,
    pub meta: RunMeta,
    pub units_total: usize,
    pub units_done: usize,
    pub units_ok: usize,
    pub current: Vec<Live>,
    pub usage: Usage,
    /// Finished units: `UnitReport` JSON plus `index`, `started_at`, `finished_at`.
    pub units: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Comparison result (`kind = "compare"`).
    #[serde(skip_serializing_if = "Value::is_null")]
    pub compare: Value,
}

impl RunRecord {
    /// Effective status: a silent "running" record is "interrupted".
    /// Apply [`Self::effective_status`]. A run that stopped reporting ends
    /// at its last heartbeat, so its duration doesn't keep growing.
    pub fn settle(&mut self, now: u64) {
        let status = self.effective_status(now);
        if status == Status::Interrupted && self.finished_at.is_none() {
            self.finished_at = Some(self.updated_at);
        }
        self.status = Some(status);
    }

    pub fn effective_status(&self, now: u64) -> Status {
        match self.status.unwrap_or(Status::Running) {
            Status::Running if now.saturating_sub(self.updated_at) > STALE_AFTER_MS => {
                Status::Interrupted
            }
            s => s,
        }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn runs_dir(home: &Path) -> PathBuf {
    home.join(RUNS_DIR)
}

// ----- recording -------------------------------------------------------------

/// Mutable recording state, shared with the writer thread.
struct Shared {
    record: RunRecord,
    dirty: bool,
    /// Set once `finish`/`fail`/`complete` has written the final state.
    closed: bool,
}

/// Records one run while it executes. Share it by reference across threads.
pub struct Recorder {
    path: PathBuf,
    shared: Arc<Mutex<Shared>>,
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
        fs::create_dir_all(&dir).ok()?;
        let now = now_ms();
        record.id = new_id(now);
        record.started_at = now;
        record.updated_at = now;
        record.status = Some(Status::Running);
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
        let (tx, rx) = mpsc::channel::<()>();
        let (thread_shared, thread_path) = (Arc::clone(&shared), path.clone());
        let writer = thread::spawn(move || {
            let mut last_write = std::time::Instant::now();
            loop {
                match rx.recv_timeout(WRITE_EVERY) {
                    Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {}
                }
                // Snapshot under the lock, write outside it, so workers
                // reporting progress never wait for the disk.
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
            stop: Mutex::new(Some(tx)),
            writer: Mutex::new(Some(writer)),
        })
    }

    pub fn id(&self) -> String {
        lock(&self.shared).record.id.clone()
    }

    /// Change the record; the writer thread persists it within a second.
    fn update(&self, f: impl FnOnce(&mut RunRecord)) {
        let mut s = lock(&self.shared);
        if !s.closed {
            f(&mut s.record);
            s.dirty = true;
        }
    }

    /// Stop the writer thread and write the final state synchronously.
    fn close(&self, f: impl FnOnce(&mut RunRecord)) {
        if let Some(tx) = lock(&self.stop).take() {
            let _ = tx.send(());
        }
        if let Some(handle) = lock(&self.writer).take() {
            let _ = handle.join();
        }
        let mut s = lock(&self.shared);
        if s.closed {
            return;
        }
        f(&mut s.record);
        let now = now_ms();
        s.record.updated_at = now;
        s.record.finished_at = Some(now);
        s.record.current.clear();
        s.record
            .units
            .sort_by_key(|u| u.get("index").and_then(Value::as_u64).unwrap_or(u64::MAX));
        s.closed = true;
        write_atomic(&self.path, &s.record);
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
            if !report.ok {
                r.error = Some(format!(
                    "{} of {} runs failed",
                    report.totals.failed, report.totals.units
                ));
            }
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
    fn planned(&self, units: usize) {
        self.update(|r| r.units_total = units);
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

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A serialised value with extra top-level fields.
fn with_fields<T: Serialize>(value: &T, fields: &[(&str, Value)]) -> Value {
    let mut v = serde_json::to_value(value).unwrap_or(Value::Null);
    if let Some(map) = v.as_object_mut() {
        for (k, x) in fields {
            map.insert((*k).to_string(), x.clone());
        }
    }
    v
}

static SEQ: AtomicUsize = AtomicUsize::new(0);

/// A time-sortable, unique id: `YYYYMMDD-HHMMSS-mmmSSSS-pppp` (UTC date and
/// time, milliseconds + a per-process sequence number, process id in hex).
fn new_id(now_ms: u64) -> String {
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
fn civil_from_days(z: i64) -> (i64, u32, u32) {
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

/// Write via a temporary file + rename so readers never see half a file.
/// On Windows the rename can fail while a reader has the file open, so it
/// is retried a few times.
fn write_atomic(path: &Path, record: &RunRecord) -> bool {
    let Ok(json) = serde_json::to_string(record) else {
        return false;
    };
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    if fs::write(&tmp, json).is_err() {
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

/// Keep only the newest `KEEP` records (ids sort by time), and clear temp
/// files left behind by crashed writers.
fn prune(dir: &Path) {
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
    let mut files = record_files(dir);
    if files.len() > KEEP {
        files.sort();
        for old in &files[..files.len() - KEEP] {
            let _ = fs::remove_file(old);
        }
    }
}

fn record_files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "json"))
                .collect()
        })
        .unwrap_or_default()
}

// ----- reading ---------------------------------------------------------------

/// Is `id` a plausible record id (and safe to use in a file name)?
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && !id.starts_with('-')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Path of a record file, if `id` is valid.
pub fn record_path(home: &Path, id: &str) -> Option<PathBuf> {
    valid_id(id).then(|| runs_dir(home).join(format!("{id}.json")))
}

/// One run in full, with its effective status.
pub fn get(home: &Path, id: &str) -> Option<RunRecord> {
    let text = fs::read_to_string(record_path(home, id)?).ok()?;
    let mut r: RunRecord = serde_json::from_str(&text).ok()?;
    r.settle(now_ms());
    Some(r)
}

/// Per-agent totals inside one run.
///
/// `units` / `ok` count the units this agent *finished* (the last agent to
/// try them). Everything else is per attempt, so with retries and fallback
/// each agent is credited with exactly its own tries, time and spend.
#[derive(Debug, Clone, Default, Serialize)]
pub struct BrandAgg {
    pub units: usize,
    pub ok: usize,
    /// Attempts this agent made, and how many succeeded.
    pub attempts: usize,
    pub attempts_ok: usize,
    /// Time spent in this agent's attempts.
    pub duration_ms: u64,
    /// Tokens and cost of this agent's attempts.
    pub usage: Usage,
}

/// A record without unit details, plus figures the dashboard lists.
#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    #[serde(flatten)]
    pub record: RunRecord,
    /// Extra attempts of the same agent across all units.
    pub retries: usize,
    /// Units rescued by a fallback agent.
    pub fallbacks: usize,
    pub by_brand: BTreeMap<String, BrandAgg>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct UnitLite {
    brand: Option<String>,
    ok: bool,
    duration_ms: u64,
    usage: Usage,
    attempts: Vec<AttemptLite>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AttemptLite {
    brand: String,
    attempt: u32,
    ok: bool,
    duration_ms: u64,
    steps: Vec<StepLite>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct StepLite {
    usage: Usage,
}

fn summarize(mut record: RunRecord) -> Summary {
    // Listings carry only the gist of a comparison (no outputs or paths).
    if let Some(entries) = record.compare.get("entries").and_then(Value::as_array) {
        let light: Vec<Value> = entries
            .iter()
            .map(|e| {
                serde_json::json!({
                    "brand": e["brand"], "ok": e["ok"], "score": e["score"],
                    "duration_ms": e["duration_ms"], "usage": e["usage"],
                })
            })
            .collect();
        record.compare = serde_json::json!({ "best": record.compare["best"], "entries": light });
    }
    let (mut retries, mut fallbacks) = (0, 0);
    let mut by_brand: BTreeMap<String, BrandAgg> = BTreeMap::new();
    for v in std::mem::take(&mut record.units) {
        let Ok(u) = serde_json::from_value::<UnitLite>(v) else {
            continue;
        };
        retries += u.attempts.iter().filter(|a| a.attempt > 1).count();
        let first = u.attempts.first().map(|a| a.brand.as_str());
        if u.ok && u.brand.as_deref() != first {
            fallbacks += 1;
        }
        if let Some(b) = &u.brand {
            let agg = by_brand.entry(b.clone()).or_default();
            agg.units += 1;
            agg.ok += usize::from(u.ok);
        }
        if u.attempts.is_empty() {
            // No attempt details: credit the unit to the agent that ran it.
            if let Some(b) = u.brand {
                let agg = by_brand.entry(b).or_default();
                agg.attempts += 1;
                agg.attempts_ok += usize::from(u.ok);
                agg.duration_ms += u.duration_ms;
                agg.usage = agg.usage.add(u.usage);
            }
        }
        for a in u.attempts {
            let agg = by_brand.entry(a.brand).or_default();
            agg.attempts += 1;
            agg.attempts_ok += usize::from(a.ok);
            agg.duration_ms += a.duration_ms;
            for s in a.steps {
                agg.usage = agg.usage.add(s.usage);
            }
        }
    }
    Summary {
        record,
        retries,
        fallbacks,
        by_brand,
    }
}

/// Parsed summaries of every record, re-reading only files that changed
/// (by modification time and size). A file that can't be read or parsed
/// right now — e.g. mid-rename on Windows — keeps its last good summary.
#[derive(Default)]
pub struct Index {
    entries: HashMap<PathBuf, (SystemTime, u64, Summary)>,
}

impl Index {
    /// Refresh from `home` and return summaries, newest first, with their
    /// effective status as of now.
    pub fn refresh(&mut self, home: &Path) -> Vec<Summary> {
        let files = record_files(&runs_dir(home));
        self.entries.retain(|p, _| files.contains(p));
        for path in files {
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let stamp = (meta.modified().unwrap_or(UNIX_EPOCH), meta.len());
            let fresh = self
                .entries
                .get(&path)
                .is_some_and(|(m, l, _)| (*m, *l) == stamp);
            if fresh {
                continue;
            }
            let parsed = fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str::<RunRecord>(&t).ok());
            if let Some(record) = parsed {
                self.entries
                    .insert(path, (stamp.0, stamp.1, summarize(record)));
            }
        }
        let now = now_ms();
        let mut out: Vec<Summary> = self
            .entries
            .values()
            .map(|(_, _, s)| {
                let mut s = s.clone();
                s.record.settle(now);
                s
            })
            .collect();
        out.sort_by(|a, b| {
            b.record
                .started_at
                .cmp(&a.record.started_at)
                .then(b.record.id.cmp(&a.record.id))
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::report::UnitReport;

    fn temp_home(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("auto-history-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        root
    }

    fn unit(ok: bool, brand: &str, attempts: &[(&str, u32)]) -> UnitReport {
        UnitReport {
            targets: vec!["/x/a.md".into()],
            ok,
            brand: Some(brand.into()),
            duration_ms: 1200,
            usage: Usage {
                input_tokens: Some(10),
                output_tokens: Some(2),
                cost_usd: Some(0.01),
            },
            attempts: attempts
                .iter()
                .map(|(b, n)| crate::exec::report::Attempt {
                    brand: (*b).into(),
                    attempt: *n,
                    ok: false,
                    duration_ms: 1,
                    error: None,
                    steps: vec![],
                    check: None,
                })
                .collect(),
        }
    }

    #[test]
    fn dates_and_ids() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_423), (2025, 12, 1));
        let id = new_id(1_764_600_000_000);
        assert!(id.starts_with("20251201-") && valid_id(&id), "{id}");
        assert!(
            !valid_id("../etc/passwd") && !valid_id("-x") && !valid_id("") && !valid_id("a.json")
        );
    }

    #[test]
    fn source_labels() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| (*v).to_string())
            }
        };
        assert_eq!(source_label(Origin::Ui, env(&[("CI", "true")])), "ui");
        assert_eq!(
            source_label(Origin::Cli, env(&[("GITHUB_ACTIONS", "true")])),
            "ci"
        );
        assert_eq!(source_label(Origin::Cli, env(&[])), "cli");
    }

    #[test]
    fn each_agent_is_credited_with_its_own_attempts() {
        // Claude fails twice (300/30 tokens, $0.03 each); codex rescues the
        // unit (500/50 tokens, no cost reported).
        use crate::exec::report::{Attempt, StepReport};
        let attempt = |brand: &str, n: u32, ok: bool, usage: Usage| Attempt {
            brand: brand.into(),
            attempt: n,
            ok,
            duration_ms: 10_000,
            error: None,
            steps: vec![StepReport {
                label: "s".into(),
                ok,
                exit_code: Some(0),
                timed_out: false,
                duration_ms: 10_000,
                usage,
                output: None,
                error: None,
            }],
            check: None,
        };
        let claude = Usage {
            input_tokens: Some(300),
            output_tokens: Some(30),
            cost_usd: Some(0.03),
        };
        let codex = Usage {
            input_tokens: Some(500),
            output_tokens: Some(50),
            cost_usd: None,
        };
        let unit = UnitReport {
            targets: vec!["/x/a.md".into()],
            ok: true,
            brand: Some("codex".into()),
            duration_ms: 31_000,
            usage: claude.add(claude).add(codex),
            attempts: vec![
                attempt("claude", 1, false, claude),
                attempt("claude", 2, false, claude),
                attempt("codex", 1, true, codex),
            ],
        };
        let record = RunRecord {
            units: vec![serde_json::to_value(&unit).unwrap()],
            ..Default::default()
        };
        let s = summarize(record);
        let (cl, cx) = (&s.by_brand["claude"], &s.by_brand["codex"]);
        assert_eq!((cl.units, cl.attempts, cl.attempts_ok), (0, 2, 0));
        assert_eq!((cx.units, cx.ok, cx.attempts, cx.attempts_ok), (1, 1, 1, 1));
        assert_eq!(
            (cl.usage.input_tokens, cl.usage.output_tokens),
            (Some(600), Some(60))
        );
        assert!((cl.usage.cost_usd.unwrap() - 0.06).abs() < 1e-9);
        assert_eq!(
            (cx.usage.input_tokens, cx.usage.cost_usd),
            (Some(500), None)
        );
        assert_eq!((cl.duration_ms, cx.duration_ms), (20_000, 10_000));
    }

    #[test]
    fn interrupted_runs_end_at_their_last_heartbeat() {
        let mut r = RunRecord {
            started_at: 1_000,
            updated_at: 61_000,
            ..Default::default()
        };
        r.settle(61_000 + STALE_AFTER_MS + 1);
        assert_eq!(r.status, Some(Status::Interrupted));
        assert_eq!(r.finished_at, Some(61_000));
    }

    #[test]
    fn lifecycle_index_and_summary() {
        let home = temp_home("life");
        let rec = Recorder::start(
            &home,
            RunRecord {
                flow: "f".into(),
                ..Default::default()
            },
        )
        .unwrap();
        rec.planned(2);
        rec.unit_started(0, "a.md");
        rec.attempt_started(0, "claude", 1);
        let mut index = Index::default();
        // The start record is on disk immediately (writes are coalesced after).
        assert_eq!(index.refresh(&home)[0].record.status, Some(Status::Running));

        rec.unit_finished(
            0,
            "a.md",
            &unit(true, "codex", &[("claude", 1), ("claude", 2), ("codex", 1)]),
        );
        rec.unit_started(1, "b.md");
        rec.unit_finished(1, "b.md", &unit(false, "claude", &[("claude", 1)]));
        let report = Report::new(
            "f",
            vec![unit(true, "codex", &[]), unit(false, "claude", &[])],
            Duration::from_secs(2),
        );
        rec.finish(&report);

        let full = get(&home, &rec.id()).unwrap();
        assert_eq!(full.status, Some(Status::Error));
        assert_eq!(full.units.len(), 2);
        assert_eq!(full.units[0]["index"], 0);
        assert!(full.units[0]["started_at"].as_u64() <= full.units[0]["finished_at"].as_u64());
        assert!(full.current.is_empty() && full.finished_at.is_some());

        let list = index.refresh(&home);
        assert_eq!(list.len(), 1);
        let s = &list[0];
        assert!(s.record.units.is_empty(), "summaries carry no unit details");
        assert_eq!((s.retries, s.fallbacks), (1, 1));
        assert_eq!(s.by_brand["codex"].ok, 1);
        assert_eq!(s.by_brand["claude"].units, 1);
    }

    #[test]
    fn dropping_an_unfinished_recorder_marks_it_interrupted() {
        let home = temp_home("drop");
        let id = {
            let rec = Recorder::start(
                &home,
                RunRecord {
                    flow: "f".into(),
                    ..Default::default()
                },
            )
            .unwrap();
            rec.id()
        };
        assert_eq!(get(&home, &id).unwrap().status, Some(Status::Interrupted));
    }

    #[test]
    fn silent_running_records_are_interrupted() {
        let r = RunRecord {
            status: Some(Status::Running),
            updated_at: 1_000,
            ..Default::default()
        };
        assert_eq!(
            r.effective_status(1_000 + STALE_AFTER_MS + 1),
            Status::Interrupted
        );
        assert_eq!(r.effective_status(2_000), Status::Running);
    }

    #[allow(dead_code)]
    fn recorder_is_shareable() {
        fn assert_sync<T: Sync>() {}
        assert_sync::<Recorder>();
    }
}
