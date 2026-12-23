//! Run history: every flow (and compare) run is recorded as `<id>.json` in
//! one per-user folder ([`runs_dir`]) and kept up to date while it runs, so
//! the web dashboard shows every run on this computer — running, done,
//! failed or interrupted — whichever auto home it ran in, and whether it
//! was started from the CLI, the UI or CI.
//!
//! - Where: `AUTO_HISTORY_DIR` if set; otherwise
//!   `~/Library/Application Support/auto/runs` (macOS),
//!   `$XDG_STATE_HOME/auto/runs` or `~/.local/state/auto/runs` (Linux),
//!   `%LOCALAPPDATA%\auto\runs` (Windows). Records written by earlier
//!   versions in `<auto home>/runs` are still read.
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

use crate::dirspec::DirSpec;
use crate::exec::report::{Report, UnitReport, UNKNOWN_FAILURE};
use crate::exec::Observer;
use crate::usage::Usage;

/// Folder (inside the auto home) holding run records.
pub const RUNS_DIR: &str = "runs";
/// How many records to keep; older ones are pruned (see [`prune_records`]
/// for the runs kept past it).
pub const KEEP: usize = 500;
/// Heartbeat interval while a run is in progress.
const HEARTBEAT: Duration = Duration::from_secs(5);
/// Writes are coalesced to at most one per this interval.
const WRITE_EVERY: Duration = Duration::from_secs(1);
/// A running record silent for this long is considered interrupted.
pub const STALE_AFTER_MS: u64 = 30_000;
/// Why a run that went silent is interrupted (it can't say so itself).
pub const STOPPED_REPORTING: &str =
    "auto stopped reporting before the run finished (Ctrl+C, a closed terminal or a crash)";
/// A failed run recorded before auto 0.2.0 whose reason can't be recovered
/// from what the record kept.
pub const NO_REASON_RECORDED: &str = "no reason recorded (run predates auto 0.2.0)";

/// `"2 of 5 runs failed"` and nothing more: how runs recorded before auto
/// 0.2.0 described a failure.
fn is_bare_count(error: &str) -> bool {
    let words: Vec<&str> = error.split_whitespace().collect();
    matches!(
        words.as_slice(),
        [n, "of", m, "runs" | "run", "failed"]
            if n.parse::<u64>().is_ok() && m.parse::<u64>().is_ok()
    )
}

/// A record as read from disk, with a reason for old failed runs
/// ([`RunRecord::explain_failure`]).
fn parse_record(text: &str) -> Option<RunRecord> {
    let mut r: RunRecord = serde_json::from_str(text).ok()?;
    r.explain_failure();
    Some(r)
}

/// The record in `path`, if it is one: a run record carries a valid id,
/// and is saved under it. Any other JSON in a runs folder (a project's own
/// `runs/` folder is read as the legacy history folder) is not a run.
fn read_record(path: &Path) -> Option<RunRecord> {
    let r = parse_record(&fs::read_to_string(path).ok()?)?;
    is_record_of(path, &r.id).then_some(r)
}

/// Whether `path` is the file of a record with this id.
pub(crate) fn is_record_of(path: &Path, id: &str) -> bool {
    valid_id(id) && path.file_stem().and_then(|s| s.to_str()) == Some(id)
}

/// A status this auto doesn't know (written by a newer one) reads as none,
/// so the record is still listed instead of failing to parse.
pub(crate) fn lenient_status<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Status>, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(v.and_then(|v| serde_json::from_value(v).ok()))
}

/// A run's status as of `now`: "running" whose heartbeat stopped
/// [`STALE_AFTER_MS`] ago is "interrupted".
pub(crate) fn effective(status: Option<Status>, updated_at: u64, now: u64) -> Status {
    match status.unwrap_or(Status::Running) {
        Status::Running if now.saturating_sub(updated_at) > STALE_AFTER_MS => Status::Interrupted,
        s => s,
    }
}

/// Whether process `pid` (a run's) is alive on this computer, and not us.
pub(crate) fn pid_alive(pid: Option<u32>) -> bool {
    pid.is_some_and(|pid| pid != std::process::id() && crate::dashboard::background::alive(pid))
}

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
    /// `--batch N`: each unit had up to N files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<u32>,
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
    /// `--var` values, `--note`, arguments after `--` and `--then` flows:
    /// what a re-run or `auto resume` needs to repeat the run faithfully.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub vars: Vec<(String, String)>,
    /// A saved chain's own variable defaults (templates, filled in per
    /// link), kept apart from `--var` values so a resume fills them in too.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub var_defaults: Vec<crate::compose::VarDefault>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub passthrough: Vec<String>,
    /// `--dir` / `--read-dir` folders (and a chain's own `dirs`), as given.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dirs: Vec<DirSpec>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub then: Vec<String>,
    /// `--max-cost` / `--raise-cost`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raise_cost: Option<f64>,
    /// How `auto resume` continued an earlier flow run (on the new run).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<ResumeMeta>,
    /// A chain run: the saved chain flow it comes from (even when `--then`
    /// added links), so a resume keeps that flow's settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_chain: Option<String>,
}

/// What a flow run made by `auto resume` did differently.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResumeMeta {
    /// `--recheck`: the files were checked again, no agent ran.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub recheck: bool,
    /// `--continue`: failed units went back into their own conversations.
    #[serde(skip_serializing_if = "std::ops::Not::not", rename = "continue")]
    pub continue_conversation: bool,
    /// `--note`: the correction every redone unit was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Units kept from the earlier run, and units run again.
    pub kept: usize,
    pub redone: usize,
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
    #[serde(deserialize_with = "lenient_status")]
    pub status: Option<Status>,
    /// `cli`, `ui` or `ci`.
    pub source: String,
    /// Labels given with `--tag` (or `AUTO_TAGS`), for finding runs later.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    pub started_at: u64,
    pub updated_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<u64>,
    /// The agent that did the work (the first one to finish a unit).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    pub cwd: String,
    /// The process running it, so `auto resume` can tell a run that was
    /// stopped from one that is still going (e.g. suspended with Ctrl+Z).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// The auto home the run used (its flows, prompts and skills).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub home: String,
    pub meta: RunMeta,
    pub units_total: usize,
    pub units_done: usize,
    pub units_ok: usize,
    /// Each unit's targets as given, in order (flow runs since 0.2.3), so
    /// `auto resume` knows the units a run never got to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub planned: Vec<Vec<String>>,
    pub current: Vec<Live>,
    pub usage: Usage,
    /// Finished units: `UnitReport` JSON plus `index`, `started_at`, `finished_at`.
    pub units: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Comparison result (`kind = "compare"`).
    #[serde(skip_serializing_if = "Value::is_null")]
    pub compare: Value,
    /// The links of a chain run (`kind = "chain"`), in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<ChainLink>,
    /// For a flow run that is one link of a chain: the chain's run id…
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// …and its position in the chain (0-based).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<usize>,
    /// A run (chain or flow) resumed from an earlier one…
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resumed_from: Option<String>,
    /// …the first run of that line of resumes…
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// …and, on the earlier run, the run that resumed it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resumed_by: Option<String>,
    /// Notes added while it ran (`auto note`), copied from the notes file
    /// when the run ends.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub live_notes: Vec<crate::notes::Note>,
}

/// One link of a recorded chain run.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChainLink {
    pub flow: String,
    /// The link's own options (from the chain definition).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub vars: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The link's own extra folders (from the chain definition).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dirs: Vec<DirSpec>,
    /// The files this link received (resolved), for resuming.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<String>,
    /// Size and content hash of each handed-over file at handover time.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stamps: Vec<FileStamp>,
    /// Copies of the handed-over files, so a resume can restore exactly
    /// what the next link received (absent when too large).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    /// Whether the link changed any of the files it received.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<bool>,
    /// The link changed nothing at all: not its files, and nothing else in
    /// its work folder's git tree (or it could not edit). KAT findings made
    /// before it travel on past it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub untouched: bool,
    /// Carried over from an earlier run by `auto resume` (not run again).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reused: bool,
    /// `pending`, `running`, `ok`, `failed` (the flow itself failed),
    /// `broken` (the flow ran but the handover is wrong) or `skipped`
    /// (an earlier link broke).
    pub status: String,
    /// The link's own run record.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    /// Files this link handed to the next one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub handover: Vec<String>,
    /// Why the link failed or the handover was refused.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
    /// The link's handover check, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
    /// The link's own `"kat"` option (from the chain definition), kept so
    /// a resume still asks it for findings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kat: Option<crate::kat::KatSpec>,
    /// The link's `"session"` option (from the chain definition).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<crate::catalog::flow::LinkSession>,
    /// The link's agent continued the previous link's conversation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub continued: bool,
    /// The findings (KAT packet) this link handed to the next one: the
    /// gate's verdict and where the checked packet is saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub findings: Option<crate::kat::KatRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_ok: Option<bool>,
    pub duration_ms: u64,
    pub usage: Usage,
}

impl RunRecord {
    /// Effective status: a silent "running" record is "interrupted".
    /// Apply [`Self::effective_status`]. A run that stopped reporting ends
    /// at its last heartbeat, so its duration doesn't keep growing.
    /// Such a run gets a stated reason too: the process can't leave one.
    pub fn settle(&mut self, now: u64) {
        let status = self.effective_status(now);
        if status == Status::Interrupted {
            if self.finished_at.is_none() {
                self.finished_at = Some(self.updated_at);
            }
            self.error.get_or_insert_with(|| STOPPED_REPORTING.into());
        }
        self.status = Some(status);
    }

    /// Records written before auto 0.2.0 kept only a count as a failed
    /// run's error ("1 of 1 runs failed") and no `reason` on failed units,
    /// though the reason was usually in the units' attempts. Fill both in
    /// for display, from the attempts where possible, and otherwise say
    /// plainly that none was recorded. The file itself is never changed.
    pub fn explain_failure(&mut self) {
        if self.status != Some(Status::Error) {
            return;
        }
        let mut units: Vec<UnitReport> = Vec::new();
        for v in &mut self.units {
            let Ok(mut u) = serde_json::from_value::<UnitReport>(v.clone()) else {
                continue;
            };
            let missing = u.reason.as_deref().is_none_or(|r| r.trim().is_empty());
            if !u.ok && missing {
                let why = u.failure();
                let why = if why == UNKNOWN_FAILURE || why.trim().is_empty() {
                    NO_REASON_RECORDED.to_string()
                } else {
                    why
                };
                if let Some(map) = v.as_object_mut() {
                    map.insert("reason".into(), Value::from(why.clone()));
                }
                u.reason = Some(why);
            }
            units.push(u);
        }
        let error = self.error.as_deref().map(str::trim).unwrap_or_default();
        if !(error.is_empty() || is_bare_count(error)) {
            return;
        }
        let derived = (self.kind.is_empty() || self.kind == "flow")
            .then(|| Report::new(&self.flow, units, Duration::ZERO).failure_summary())
            .flatten();
        self.error = Some(match derived {
            Some(summary) => summary,
            None if error.is_empty() => NO_REASON_RECORDED.into(),
            None => format!("{error}: {NO_REASON_RECORDED}"),
        });
    }

    /// Whether the process that ran it is still alive (on this computer).
    pub fn process_alive(&self) -> bool {
        pid_alive(self.pid)
    }

    pub fn effective_status(&self, now: u64) -> Status {
        effective(self.status, self.updated_at, now)
    }

    /// Whether the run did any work worth keeping (see [`pick::worked`]):
    /// a run that failed before any agent started is run again, not resumed.
    pub fn did_work(&self) -> bool {
        let units: Vec<pick::UnitWork> = self
            .units
            .iter()
            .filter_map(|u| serde_json::from_value(u.clone()).ok())
            .collect();
        let links: Vec<pick::LinkWork> = self
            .chain
            .iter()
            .map(|l| pick::LinkWork {
                status: l.status.clone(),
                run_id: l.run_id.clone(),
            })
            .collect();
        pick::worked(
            &self.kind,
            self.status,
            self.planned.len(),
            self.current.len(),
            &units,
            &links,
        )
    }
}

/// A run's tags: those given with `--tag`, plus `AUTO_TAGS` (comma-
/// separated, e.g. set by CI), each once, in order.
pub fn run_tags(given: &[String]) -> Vec<String> {
    let env = std::env::var("AUTO_TAGS").unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    for t in given.iter().map(String::as_str).chain(env.split(',')) {
        let t = t.trim();
        if valid_tag(t) && !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    }
    out
}

/// 1–40 characters: letters, digits and `- _ . / : @ +`.
pub fn valid_tag(t: &str) -> bool {
    (1..=40).contains(&t.chars().count())
        && t.chars()
            .all(|c| c.is_alphanumeric() || "-_./:@+".contains(c))
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Where runs are recorded (see the module docs). Falls back to
/// `<home>/runs` when no per-user folder can be found (and in tests).
pub fn runs_dir(home: &Path) -> PathBuf {
    user_runs_dir().unwrap_or_else(|| home.join(RUNS_DIR))
}

/// The per-user history folder, if this system has one.
fn user_runs_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("AUTO_HISTORY_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    if cfg!(test) {
        return None; // tests record into their own temporary homes
    }
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library").join("Application Support")
    } else {
        var("XDG_STATE_HOME").or_else(|| var("HOME").map(|h| h.join(".local").join("state")))?
    };
    Some(base.join("auto").join(RUNS_DIR))
}

/// Folders to read records from: the history folder, plus `<home>/runs`
/// from earlier versions.
fn read_dirs(home: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![runs_dir(home)];
    let legacy = home.join(RUNS_DIR);
    if !dirs.contains(&legacy) {
        dirs.push(legacy);
    }
    dirs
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
fn write_atomic_with<T: Serialize>(path: &Path, value: &T, sync: bool) -> bool {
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

/// Keep about the newest `KEEP` records (ids sort by time), and clear temp
/// files left behind by crashed writers and locks left by dead resumes.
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
const PROTECT_FOR_MS: u64 = 14 * 86_400_000;
/// The most records kept, whatever they are (runs in progress aside).
pub const HARD_CAP: usize = 2 * KEEP;

/// Remove the oldest of `files` (sorted, oldest first) until `KEEP` are
/// left. Kept past that ([`keep_past_limit`]): runs in progress, and runs
/// `auto resume` could still continue — up to [`HARD_CAP`] records, past
/// which the oldest of those go too (never a run in progress). A chain's
/// links go with it.
fn prune_records(files: &[PathBuf], now: u64) {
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
fn in_progress(h: &pick::RunHead, now: u64) -> bool {
    effective(h.status, h.updated_at, now) == Status::Running
        || (h.status == Some(Status::Running) && pid_alive(h.pid))
}

/// Whether pruning keeps this record past [`KEEP`]: a run in progress, a
/// run `auto resume` could still continue (failed or interrupted, work
/// done, not resumed yet, younger than [`PROTECT_FOR_MS`]), or a link of a
/// chain that is kept.
fn keep_past_limit(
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

/// Path of a record file, if `id` is valid (and, for reading, exists in
/// one of the history folders).
pub fn record_path(home: &Path, id: &str) -> Option<PathBuf> {
    if !valid_id(id) {
        return None;
    }
    let name = format!("{id}.json");
    let dirs = read_dirs(home);
    dirs.iter()
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
        .or_else(|| dirs.first().map(|d| d.join(&name)))
}

/// One run in full, with its effective status.
pub fn get(home: &Path, id: &str) -> Option<RunRecord> {
    let mut r = read_record(&record_path(home, id)?)?;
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

/// A file's size and content hash (FNV-1a, stable across versions).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileStamp {
    pub path: String,
    pub size: u64,
    pub hash: String,
}

impl FileStamp {
    /// Stamp a file as it is now (`None` if it can't be read). A folder
    /// is stamped by its content files (see [`crate::tree`]): `size` is how
    /// many, `hash` covers each one's path and content.
    pub fn of(path: &Path) -> Option<FileStamp> {
        if path.is_dir() {
            let listing: String = crate::tree::fingerprint(&[path.to_path_buf()])
                .iter()
                .map(|(f, h)| format!("{}\0{h:016x}\n", f.display()))
                .collect();
            return Some(FileStamp {
                path: path.display().to_string(),
                size: listing.lines().count() as u64,
                hash: fnv_hex(listing.as_bytes()),
            });
        }
        // Only a regular file is read: a FIFO or a link to `/dev/zero`
        // would never end.
        if !fs::metadata(path).is_ok_and(|m| m.is_file()) {
            return None;
        }
        let bytes = fs::read(path).ok()?;
        Some(FileStamp {
            path: path.display().to_string(),
            size: bytes.len() as u64,
            hash: fnv_hex(&bytes),
        })
    }
}

/// A content hash (64-bit FNV-1a, hex): cheap and stable, for telling
/// whether a file changed, never for security. KAT also hashes a prefix
/// of a file to tell "only appended to" from "changed".
pub fn fnv_hex(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Runs `auto resume` can continue: chains, and flow runs of their own
/// (not a chain's link, not a comparison), newest first.
pub fn resumable_runs(home: &Path) -> Vec<RunRecord> {
    runs_where(home, |r| {
        r.kind == "chain" || (r.kind == "flow" && r.parent.is_none())
    })
}

/// Every recorded run, newest first, with its effective status (listings
/// read the light [`pick::heads`] instead).
#[cfg(test)]
pub fn all_runs(home: &Path) -> Vec<RunRecord> {
    runs_where(home, |_| true)
}

fn runs_where(home: &Path, keep: impl Fn(&RunRecord) -> bool) -> Vec<RunRecord> {
    let mut out: Vec<RunRecord> = read_dirs(home)
        .iter()
        .flat_map(|d| record_files(d))
        .filter_map(|p| read_record(&p))
        .filter(|r| keep(r))
        .map(|mut r| {
            r.settle(now_ms());
            r
        })
        .collect();
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

/// Change a finished record on disk (e.g. mark it resumed).
pub fn annotate(home: &Path, id: &str, f: impl FnOnce(&mut RunRecord)) -> bool {
    let Some(path) = record_path(home, id) else {
        return false;
    };
    let Some(mut record) = fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<RunRecord>(&t).ok())
    else {
        return false;
    };
    f(&mut record);
    write_atomic(&path, &record)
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
    /// The "cost limit reached" message, when the run's cost cap stopped it
    /// (listings carry no unit details to find it in).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_limit: Option<String>,
    /// Tool calls refused for want of an approval (each unit's repeats
    /// counted once), and the units that had any.
    pub refused: usize,
    pub refused_units: usize,
    /// Failed attempts by why they failed ([`failure_kind`]): what retries
    /// and fallbacks were spent on. Left out when none failed.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub failures: BTreeMap<String, usize>,
}

/// Why an attempt failed, as one short phrase the dashboard groups by:
/// `cost cap`, `read-only folder`, `timed out`, `check failed`,
/// `no change`, `agent missing`, else `agent error`. `error` is the
/// attempt's error or, without one, its failed step's.
pub fn failure_kind(error: Option<&str>, timed_out: bool, check_failed: bool) -> &'static str {
    let e = error.unwrap_or("");
    if e.contains("cost limit reached") {
        "cost cap"
    } else if e.starts_with("read-only folder changed") {
        "read-only folder"
    } else if timed_out || e.contains("timed out") {
        "timed out"
    } else if check_failed || e.starts_with("check failed") {
        "check failed"
    } else if e.contains("no target file was changed") {
        "no change"
    } else if e.contains("is not installed") {
        "agent missing"
    } else {
        "agent error"
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct UnitLite {
    brand: Option<String>,
    ok: bool,
    duration_ms: u64,
    usage: Usage,
    attempts: Vec<AttemptLite>,
    /// Kept from the run `auto resume` continued: counted there, not here.
    reused: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AttemptLite {
    brand: String,
    attempt: u32,
    ok: bool,
    duration_ms: u64,
    error: Option<String>,
    steps: Vec<StepLite>,
    check: Option<CheckLite>,
    /// `auto resume --recheck`: files checked, no agent ran.
    rechecked: bool,
}

impl AttemptLite {
    fn failure(&self) -> &'static str {
        let step = self.steps.iter().find(|s| !s.ok && s.error.is_some());
        failure_kind(
            self.error
                .as_deref()
                .or(step.and_then(|s| s.error.as_deref())),
            self.steps.iter().any(|s| s.timed_out),
            self.check.as_ref().is_some_and(|c| !c.ok),
        )
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct StepLite {
    usage: Usage,
    denied: Vec<String>,
    ok: bool,
    timed_out: bool,
    error: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CheckLite {
    ok: bool,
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
    // Listings don't need every unit's targets.
    record.planned = Vec::new();
    let (mut retries, mut fallbacks) = (0, 0);
    let (mut refused, mut refused_units) = (0, 0);
    let mut cost_limit: Option<String> = None;
    let mut failures: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_brand: BTreeMap<String, BrandAgg> = BTreeMap::new();
    for v in std::mem::take(&mut record.units) {
        let Ok(u) = serde_json::from_value::<UnitLite>(v) else {
            continue;
        };
        // Kept from an earlier run (counted there), or fixed by hand and
        // rechecked (no agent did the work): not this run's agent work.
        if u.reused || (!u.attempts.is_empty() && u.attempts.iter().all(|a| a.rechecked)) {
            continue;
        }
        retries += u.attempts.iter().filter(|a| a.attempt > 1).count();
        let mut denied: Vec<&str> = Vec::new();
        for d in u
            .attempts
            .iter()
            .flat_map(|a| &a.steps)
            .flat_map(|s| &s.denied)
        {
            if !denied.contains(&d.as_str()) {
                denied.push(d);
            }
        }
        refused += denied.len();
        refused_units += usize::from(!denied.is_empty());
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
        for a in u.attempts.into_iter().filter(|a| !a.rechecked) {
            if !a.ok {
                *failures.entry(a.failure().to_string()).or_default() += 1;
            }
            if let Some(e) = a
                .error
                .as_deref()
                .filter(|e| e.contains("cost limit reached"))
            {
                cost_limit.get_or_insert_with(|| e.to_string());
            }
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
        cost_limit,
        refused,
        refused_units,
        failures,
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
        let files: Vec<PathBuf> = read_dirs(home)
            .iter()
            .flat_map(|d| record_files(d))
            .collect();
        let listed: std::collections::HashSet<&PathBuf> = files.iter().collect();
        self.entries.retain(|p, _| listed.contains(p));
        let now = now_ms();
        for path in files.iter().cloned() {
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let stamp = (meta.modified().unwrap_or(UNIX_EPOCH), meta.len());
            // Unchanged files are skipped — except live runs: on filesystems
            // with coarse timestamps a heartbeat of the same size could look
            // unchanged, and a live run is exactly what must stay current.
            // A record left "running" by a run that was stopped (Ctrl+C) is
            // settled, not live: it isn't read again on every refresh.
            let fresh = self.entries.get(&path).is_some_and(|(m, l, s)| {
                (*m, *l) == stamp && s.record.effective_status(now) != Status::Running
            });
            if fresh {
                continue;
            }
            if let Some(record) = read_record(&path) {
                self.entries
                    .insert(path, (stamp.0, stamp.1, summarize(record)));
            }
        }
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

pub mod handover;
pub mod pick;
#[cfg(test)]
mod tests;
