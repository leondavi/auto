//! `auto resume [ID]`: continue a run that didn't finish, keeping the work
//! that already succeeded (and was paid for).
//!
//! - **Which run:** a full id, or a unique start or end of one. Without an
//!   id: the newest unfinished run started in this folder (for chains,
//!   anywhere when this folder has none). A chain goes to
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
mod units;

use std::path::Path;

use anyhow::{bail, Context, Result};

use crate::cli::FlowArgs;
use crate::config::Workspace;
use crate::history::{self, RunRecord, Status};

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
    let records = history::resumable_runs(&ws.home);
    let mut record = match find(&records, o.id.as_deref()) {
        Ok(r) => r.clone(),
        Err(e) => return Err(explain_missing(ws, o.id.as_deref()).unwrap_or(e)),
    };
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
    let alive = record.process_alive();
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

/// Whether `--jobs` was given to `auto resume` on the command line: its
/// default (1) can't tell `-j 1` from no option at all.
fn jobs_given() -> bool {
    use clap::{parser::ValueSource, CommandFactory};
    crate::cli::Cli::command()
        .try_get_matches_from(std::env::args_os())
        .ok()
        .and_then(|m| {
            let resume = m.subcommand_matches("resume")?;
            Some(resume.value_source("jobs") == Some(ValueSource::CommandLine))
        })
        .unwrap_or(false)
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

/// A run that `auto resume` with no id may pick: failed or interrupted
/// (or still marked running by a process that is gone), not resumed yet,
/// and not part of an agent handover (`auto handover`/`takeover` continue
/// those).
fn unfinished(r: &&RunRecord) -> bool {
    let stopped = match r.status {
        Some(Status::Error | Status::Interrupted) => true,
        Some(Status::Running) => r.pid.is_some() && !r.process_alive(),
        _ => false,
    };
    stopped && r.resumed_by.is_none() && !r.tags.iter().any(|t| t.starts_with("handover:"))
}

/// The run `query` names, or the newest unfinished one: in this folder,
/// else (chains only, as before) anywhere.
pub(crate) fn find<'r>(records: &'r [RunRecord], query: Option<&str>) -> Result<&'r RunRecord> {
    let Some(q) = query else {
        let here = std::env::current_dir()
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        return records
            .iter()
            .filter(unfinished)
            .find(|r| r.cwd == here)
            .or_else(|| {
                records
                    .iter()
                    .filter(unfinished)
                    .find(|r| r.kind == "chain")
            })
            .context("no failed or interrupted run to resume here (see `auto dashboard`, or pass a run id)");
    };
    if let Some(r) = records.iter().find(|r| r.id == q) {
        return Ok(r);
    }
    let matches: Vec<&RunRecord> = records
        .iter()
        .filter(|r| r.id.starts_with(q) || r.id.ends_with(q))
        .collect();
    match matches.as_slice() {
        [one] => Ok(one),
        [] => bail!("no run matches '{q}' (see `auto dashboard` for run ids)"),
        many => bail!(
            "'{q}' matches {} runs: {} — give more of the id",
            many.len(),
            many.iter()
                .take(4)
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

#[cfg(test)]
mod tests;
