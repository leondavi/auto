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

mod recorder;
mod store;
mod summary;

pub use recorder::*;
pub use store::*;
pub use summary::*;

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

pub mod handover;
pub mod pick;
#[cfg(test)]
mod tests;
