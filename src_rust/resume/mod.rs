//! `auto resume [ID]`: continue a run that didn't finish, keeping the work
//! that already succeeded (and was paid for).
//!
//! - **Which run:** a full id, or a unique start or end of one. Without an
//!   id: the newest unfinished run started in this folder or one inside
//!   it (a run from elsewhere only by its id). A chain goes to
//!   [`crate::chain::resume`], a flow run to [`flow`].
//! - **A flow run:** units that succeeded are kept; failed units run again,
//!   and so do units an interrupted run never finished. Each one's first
//!   attempt is told why it failed last time (the same text a retry gets).
//!   Files are not restored: the agent continues from what was left.
//! - **`--note`:** an instruction added to the run's own note, for every
//!   unit or link that runs again.
//! - **`--recheck`:** the files were fixed by hand: check them again
//!   without running an agent.
//! - **`--continue`:** each failed unit goes back into its own agent
//!   conversation (Claude: a copy of it), so the agent keeps what it read.
//! - **Options:** the original run's, with those given to `auto resume`
//!   taking precedence. It runs in the original folder and auto home, with
//!   the flow as it is *now*, so a prompt fixed since is used.
//! - **Safety:** a lock keeps two resumes of one run apart; a run is
//!   resumed once (`--again` to resume it a second time); a run whose
//!   process is still alive (e.g. suspended) is never resumed under it.

mod flow;
mod lock;
mod process;
mod units;

use std::path::Path;

use anyhow::{bail, Context, Result};

use crate::cli::FlowArgs;
use crate::config::Workspace;
use crate::history::pick::{self, Here, RunHead};
use crate::history::{self, RunRecord, Status};

pub(crate) use lock::prune as prune_locks;
pub(crate) use lock::Lock;

/// What `auto resume` was asked to do.
#[derive(Debug, Default)]
pub struct ResumeOptions {
    pub id: Option<String>,
    /// Chains: start at this link (1-based) instead of the first one not ok.
    pub from: Option<usize>,
    /// Chains: keep the handed-over files as they are now.
    pub as_is: bool,
    pub recheck: bool,
    pub again: bool,
    /// Flows: reopen each failed unit's own agent conversation.
    pub continue_conversation: bool,
    /// Overrides for the original run's options.
    pub overrides: FlowArgs,
    /// Where the resume was started (`None`: the command line).
    pub origin: Option<history::Origin>,
}

pub fn resume(ws: &Workspace, mut o: ResumeOptions) -> Result<()> {
    let heads: Vec<RunHead> = pick::heads(&ws.home)
        .into_iter()
        .filter(RunHead::resumable_kind)
        .collect();
    let head = match find(&heads, o.id.as_deref()) {
        Ok(h) => h,
        Err(e) => return Err(explain_missing(ws, o.id.as_deref()).unwrap_or(e)),
    };
    let mut record = history::get(&ws.home, &head.id)
        .with_context(|| format!("run {} could not be read from the history", head.id))?;
    check_process(&mut record)?;
    // Paths given to `auto resume` are relative to where you are; the run
    // continues in its own folder.
    let here = std::env::current_dir().context("reading current directory")?;
    anchor(&mut o.overrides, &here);
    if record.kind == "chain" {
        return crate::chain::resume::resume(ws, &record, o);
    }
    flow::resume(ws, &record, o)
}

/// A run's status can lag behind its process: Ctrl+C leaves it "running"
/// until its heartbeat goes stale, and a suspended run looks interrupted
/// while its process waits to carry on. Trust the process when it's known.
fn check_process(record: &mut RunRecord) -> Result<()> {
    let alive = still_running(record.pid, record.started_at);
    match record.status {
        Some(Status::Running | Status::Interrupted) if alive => bail!(
            "run {} is still running (process {}) — stop it before resuming it",
            record.id,
            record.pid.unwrap_or_default()
        ),
        Some(Status::Running) if record.pid.is_some() => {
            record.status = Some(Status::Interrupted);
            record
                .error
                .get_or_insert_with(|| history::STOPPED_REPORTING.into());
        }
        _ => {}
    }
    Ok(())
}

/// The run as it is on disk now, once its resume lock is held: another
/// resume may have finished with it in the meantime.
pub(crate) fn reread(home: &Path, record: &RunRecord) -> Result<RunRecord> {
    let mut now = history::get(home, &record.id).unwrap_or_else(|| record.clone());
    check_process(&mut now)?;
    Ok(now)
}

/// Whether the run's process is still alive. A process id can be reused
/// (after a crash or a restart, and soon on Windows): a process that
/// started after the run did is another program, not the run.
fn still_running(pid: Option<u32>, started_at: u64) -> bool {
    if !history::pid_alive(pid) {
        return false;
    }
    let started = pid.and_then(process::started_ms);
    !matches!(started, Some(t) if started_at > 0 && t > started_at + 5_000)
}

/// Make relative report files and folders given to `auto resume` absolute.
fn anchor(o: &mut FlowArgs, here: &Path) {
    let abs = |p: &String| {
        let path = crate::config::expand_tilde(p);
        if path.is_absolute() {
            p.clone()
        } else {
            here.join(path).display().to_string()
        }
    };
    o.dirs = o.dirs.iter().map(abs).collect();
    o.read_dirs = o.read_dirs.iter().map(abs).collect();
    o.report = o.report.take().map(|p| here.join(p));
    o.markdown = o.markdown.take().map(|p| here.join(p));
}

/// Runs `auto resume` doesn't take, explained: a chain's link, a comparison.
fn explain_missing(ws: &Workspace, query: Option<&str>) -> Option<anyhow::Error> {
    let r = history::get(&ws.home, query?)?;
    Some(match (&r.parent, r.kind.as_str()) {
        (Some(chain), _) => anyhow::anyhow!(
            "run {} is link {} of chain run {chain} — resume the chain: auto resume {chain}",
            r.id,
            r.link.map_or(0, |l| l + 1)
        ),
        (_, "compare") => anyhow::anyhow!(
            "run {} is a comparison — run `auto compare` again instead",
            r.id
        ),
        _ => return None,
    })
}

/// A run's status as `auto resume` sees it: one still marked running whose
/// process is gone was interrupted (its heartbeat goes stale only later).
pub(crate) fn status_now(r: &RunHead) -> Option<Status> {
    match r.status {
        Some(Status::Running) if r.pid.is_some() && !still_running(r.pid, r.started_at) => {
            Some(Status::Interrupted)
        }
        s => s,
    }
}

/// A run that `auto resume <id>` takes: failed or interrupted (or still
/// marked running by a process that is gone), with work done (a run that
/// failed before any agent started is run again instead), not resumed
/// yet, and not part of an agent handover (`auto handover`/`takeover`
/// continue those). (One whose process is still alive under it is
/// refused when resumed: see [`suspended`].)
pub(crate) fn resumable(r: &RunHead) -> bool {
    r.resumable_kind()
        && r.worked
        && r.resumed_by.is_none()
        && !r.tags.iter().any(|t| t.starts_with("handover:"))
        && matches!(status_now(r), Some(Status::Error | Status::Interrupted))
}

/// An interrupted-looking run whose process is still alive (suspended
/// with Ctrl+Z): `auto resume` refuses it until it is stopped.
pub(crate) fn suspended(r: &RunHead) -> bool {
    r.status == Some(Status::Interrupted) && still_running(r.pid, r.started_at)
}

/// A run that `auto resume` with no id may pick: [`resumable`], and not a
/// timer's run (the timer decides what runs next: resume one by its id).
fn unfinished(r: &&RunHead) -> bool {
    resumable(r) && !crate::timer::is_timer_run(&r.tags)
}

/// The run `query` names, or the newest unfinished one started in this
/// folder (or one inside it). A run from another folder is resumed only by
/// its id: resuming it runs a paid agent in that other project.
pub(crate) fn find<'r>(records: &'r [RunHead], query: Option<&str>) -> Result<&'r RunHead> {
    let Some(q) = query else {
        let here = Here::current()?;
        if let Some(r) = records
            .iter()
            .filter(unfinished)
            .find(|r| here.holds(&r.cwd))
        {
            return Ok(r);
        }
        let elsewhere: Vec<String> = records
            .iter()
            .filter(unfinished)
            .take(3)
            .map(|r| format!("  auto resume {}   ({} in {})", r.id, r.flow, r.cwd))
            .collect();
        if elsewhere.is_empty() {
            bail!("no failed or interrupted run to resume here (`auto runs --status error` lists them; pass a run id)");
        }
        bail!(
            "no failed or interrupted run was started in {} — runs from other folders are resumed only by their id:\n{}",
            here.path.display(),
            elsewhere.join("\n")
        );
    };
    pick::by_query(records, q)
}

#[cfg(test)]
mod tests;
