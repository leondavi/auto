//! Picking a run, shared by `auto resume` and `auto note`: a light listing
//! of the history (no unit details, prompts or replies, so it stays quick
//! with hundreds of records), the "this folder" rule, matching a full id or
//! a unique start or end of one, and whether a run did any work.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::de::IgnoredAny;
use serde::Deserialize;

use super::{effective, is_record_of, lenient_status, now_ms, read_dirs, record_files, Status};

/// What picking a run needs to know of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunHead {
    pub id: String,
    pub kind: String,
    pub flow: String,
    /// As recorded; [`heads`] gives it as of now (a silent run is
    /// interrupted).
    pub status: Option<Status>,
    pub tags: Vec<String>,
    pub started_at: u64,
    pub updated_at: u64,
    pub cwd: String,
    pub pid: Option<u32>,
    pub parent: Option<String>,
    pub link: Option<usize>,
    pub resumed_by: Option<String>,
    /// The run ids of a chain's links.
    pub links: Vec<String>,
    /// It did work worth keeping ([`worked`]).
    pub worked: bool,
}

impl RunHead {
    /// Whether the process that ran it is still alive (on this computer).
    pub fn process_alive(&self) -> bool {
        super::pid_alive(self.pid)
    }

    /// A chain, or a flow run of its own: what `auto resume` continues.
    pub fn resumable_kind(&self) -> bool {
        self.kind == "chain" || (self.kind == "flow" && self.parent.is_none())
    }
}

/// A record file, read for its head only.
#[derive(Deserialize, Default)]
#[serde(default)]
struct HeadFile {
    id: String,
    kind: String,
    flow: String,
    #[serde(deserialize_with = "lenient_status")]
    status: Option<Status>,
    tags: Vec<String>,
    started_at: u64,
    updated_at: u64,
    cwd: String,
    pid: Option<u32>,
    parent: Option<String>,
    link: Option<usize>,
    resumed_by: Option<String>,
    planned: Vec<IgnoredAny>,
    current: Vec<IgnoredAny>,
    units: Vec<UnitWork>,
    chain: Vec<LinkWork>,
}

/// Of a finished unit, only whether an agent worked on it.
#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct UnitWork {
    reused: bool,
    /// Missing in records too old to say: counted as work.
    attempts: Option<Vec<AttemptWork>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AttemptWork {
    steps: Option<Vec<IgnoredAny>>,
    rechecked: bool,
}

impl UnitWork {
    /// Kept from an earlier run, rechecked, or an agent ran a step (the
    /// rule `auto` uses to offer `auto resume` when a run fails).
    fn worked(&self) -> bool {
        self.reused
            || self.attempts.as_ref().is_none_or(|attempts| {
                attempts
                    .iter()
                    .any(|a| a.rechecked || a.steps.as_ref().is_none_or(|s| !s.is_empty()))
            })
    }
}

/// Of a chain's link, whether it ran.
#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct LinkWork {
    pub(crate) status: String,
    pub(crate) run_id: Option<String>,
}

/// Whether a run did work `auto resume` would keep: a chain whose links
/// got going; a flow run with a unit an agent worked on, a unit going when
/// it stopped, or a plan made before it was stopped from outside. A run
/// that failed before any agent started (a pattern that matched nothing, a
/// missing agent) has nothing to keep: it is run again instead.
pub(crate) fn worked(
    kind: &str,
    status: Option<Status>,
    planned: usize,
    current: usize,
    units: &[UnitWork],
    links: &[LinkWork],
) -> bool {
    if kind == "chain" {
        return links
            .iter()
            .any(|l| l.run_id.is_some() || !matches!(l.status.as_str(), "" | "pending"));
    }
    current > 0
        || units.iter().any(UnitWork::worked)
        || (matches!(status, Some(Status::Interrupted | Status::Running)) && planned > 0)
}

/// The head of the record in `path` (as recorded), if it is a record.
pub(crate) fn read_head(path: &Path) -> Option<RunHead> {
    let f: HeadFile = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    if !is_record_of(path, &f.id) {
        return None;
    }
    let worked = worked(
        &f.kind,
        f.status,
        f.planned.len(),
        f.current.len(),
        &f.units,
        &f.chain,
    );
    Some(RunHead {
        links: f.chain.into_iter().filter_map(|l| l.run_id).collect(),
        id: f.id,
        kind: f.kind,
        flow: f.flow,
        status: f.status,
        tags: f.tags,
        started_at: f.started_at,
        updated_at: f.updated_at,
        cwd: f.cwd,
        pid: f.pid,
        parent: f.parent,
        link: f.link,
        resumed_by: f.resumed_by,
        worked,
    })
}

/// Every recorded run, newest first, with its status as of now.
pub fn heads(home: &Path) -> Vec<RunHead> {
    let now = now_ms();
    let mut out: Vec<RunHead> = read_dirs(home)
        .iter()
        .flat_map(|d| record_files(d))
        .filter_map(|p| read_head(&p))
        .map(|mut h| {
            h.status = Some(effective(h.status, h.updated_at, now));
            h
        })
        .collect();
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

/// Where a command was run, for "a run started here": this folder or one
/// inside it. From the home folder (or above), "inside" is every project,
/// so only a run started right there counts.
#[derive(Debug, Clone)]
pub struct Here {
    pub path: PathBuf,
    broad: bool,
}

impl Here {
    pub fn current() -> Result<Here> {
        let path = std::env::current_dir().context("reading current directory")?;
        Ok(Here::at(path))
    }

    pub fn at(path: PathBuf) -> Here {
        let broad = crate::access::too_broad(&path);
        Here { path, broad }
    }

    /// Whether a run started in `cwd` was started here.
    pub fn holds(&self, cwd: &str) -> bool {
        if cwd.is_empty() {
            return false;
        }
        let cwd = Path::new(cwd);
        if self.broad {
            cwd == self.path
        } else {
            cwd.starts_with(&self.path)
        }
    }
}

/// Something with a run id.
pub trait HasId {
    fn run_id(&self) -> &str;
}

impl HasId for RunHead {
    fn run_id(&self) -> &str {
        &self.id
    }
}

impl HasId for super::RunRecord {
    fn run_id(&self) -> &str {
        &self.id
    }
}

/// The run `q` names: its full id, or a unique start or end of one.
pub fn by_query<'r, T: HasId>(runs: &'r [T], q: &str) -> Result<&'r T> {
    if let Some(r) = runs.iter().find(|r| r.run_id() == q) {
        return Ok(r);
    }
    let matches: Vec<&T> = runs
        .iter()
        .filter(|r| r.run_id().starts_with(q) || r.run_id().ends_with(q))
        .collect();
    match matches.as_slice() {
        [one] => Ok(one),
        [] => Err(crate::term::hinted(
            &format!("no run matches '{q}'"),
            "`auto runs` lists run ids",
        )),
        many => bail!(
            "'{q}' matches {} runs: {} — give more of the id",
            many.len(),
            many.iter()
                .take(4)
                .map(|r| r.run_id())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}
