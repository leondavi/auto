//! `auto runs`: the run history, listed from the command line (newest
//! first), so a run id never needs the dashboard.

use std::path::Path;

use anyhow::Result;
use serde_json::json;

use crate::cli::RunStatus;
use crate::config::Workspace;
use crate::history::{self, RunRecord, Status};
use crate::term;

/// `auto runs [--here] [--status S] [--limit N] [--json]`.
pub fn list(
    ws: &Workspace,
    here: bool,
    status: Option<RunStatus>,
    limit: usize,
    json_out: bool,
) -> Result<()> {
    let cwd = std::env::current_dir().ok();
    let wanted = status.map(|s| match s {
        RunStatus::Running => Status::Running,
        RunStatus::Done => Status::Done,
        RunStatus::Error => Status::Error,
        RunStatus::Interrupted => Status::Interrupted,
    });
    let runs: Vec<RunRecord> = history::all_runs(&ws.home)
        .into_iter()
        // A chain's links are listed under their chain.
        .filter(|r| r.parent.is_none())
        .filter(|r| !here || cwd.as_deref().is_some_and(|c| inside(Path::new(&r.cwd), c)))
        .filter(|r| wanted.is_none() || r.status == wanted)
        .take(if limit == 0 { usize::MAX } else { limit })
        .collect();
    if json_out {
        let list: Vec<_> = runs.iter().map(entry).collect();
        return term::json(&json!({
            "kind": "runs",
            "history_dir": history::runs_dir(&ws.home).display().to_string(),
            "runs": list,
        }));
    }
    if runs.is_empty() {
        term::dim(if here || status.is_some() {
            "no runs match"
        } else {
            "no runs recorded yet — run a flow: auto <flow> -p <file>"
        });
        return Ok(());
    }
    for r in &runs {
        let (mark, label) = match r.status {
            Some(Status::Done) => (term::green("✓"), "done"),
            Some(Status::Error) => (term::red("✗"), "error"),
            Some(Status::Running) => (term::cyan("●"), "running"),
            Some(Status::Interrupted) => {
                (term::paint("◐", term::palette::AMBER, true), "interrupted")
            }
            None => (term::muted("?"), "unknown"),
        };
        let cost = r
            .usage
            .cost_usd
            .map(|c| format!("${c:.2}"))
            .unwrap_or_else(|| "—".into());
        println!(
            "{mark} {}  {}  {}  {}  {}",
            term::silver(&r.id),
            term::accent(&r.flow),
            term::muted(label),
            term::muted(&cost),
            term::muted(&term::plain(&r.cwd))
        );
        if let Some(e) = r
            .error
            .as_deref()
            .filter(|_| r.status == Some(Status::Error))
        {
            println!(
                "    {}",
                term::muted(&crate::exec::report::one_line(&term::plain(e), 120))
            );
        }
    }
    term::dim(
        "continue a failed run: auto resume <id> · steer a running one: auto note <id> \"…\"",
    );
    Ok(())
}

/// One run, as `auto runs --json` lists it.
fn entry(r: &RunRecord) -> serde_json::Value {
    let failed = matches!(r.status, Some(Status::Error | Status::Interrupted));
    json!({
        "id": r.id,
        "kind": r.kind,
        "flow": r.flow,
        "status": r.status,
        "started_at": r.started_at,
        "finished_at": r.finished_at,
        "cwd": r.cwd,
        "cost_usd": r.usage.cost_usd,
        "units": r.units_total,
        "units_ok": r.units_ok,
        "tags": r.tags,
        "error": r.error,
        "resumed_by": r.resumed_by,
        "resume": (failed && r.resumed_by.is_none() && r.kind != "compare")
            .then(|| format!("auto resume {}", r.id)),
    })
}

/// Is `dir` the folder `base` or inside it?
fn inside(dir: &Path, base: &Path) -> bool {
    dir.starts_with(base)
}
