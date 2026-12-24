//! `auto runs`: the run history, listed from the command line (newest
//! first), so a run id never needs the dashboard.

use anyhow::Result;
use serde::Deserialize;
use serde_json::json;

use crate::cli::RunStatus;
use crate::config::Workspace;
use crate::history::pick::{self, Here, RunHead};
use crate::history::{self, Status};
use crate::term;

/// What a listing shows of a run beyond its head, read only for the runs
/// listed (unit details, prompts and replies are skipped).
#[derive(Deserialize, Default)]
#[serde(default)]
struct Tail {
    finished_at: Option<u64>,
    units_total: usize,
    units_ok: usize,
    error: Option<String>,
    usage: TailUsage,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TailUsage {
    cost_usd: Option<f64>,
}

/// A listed run: its head (status as of now) and its tail.
struct Line {
    head: RunHead,
    tail: Tail,
}

fn tail_of(ws: &Workspace, id: &str) -> Tail {
    history::record_path(&ws.home, id)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// `auto runs [--here] [--status S] [--tag T] [--flow F] [--limit N] [--json]`.
pub fn list(
    ws: &Workspace,
    here_only: bool,
    status: Option<RunStatus>,
    (tag, flow): (Option<&str>, Option<&str>),
    limit: usize,
    json_out: bool,
) -> Result<()> {
    let here = Here::current()?;
    let wanted = status.map(|s| match s {
        RunStatus::Running => Status::Running,
        RunStatus::Done => Status::Done,
        RunStatus::Error => Status::Error,
        RunStatus::Interrupted => Status::Interrupted,
    });
    let runs: Vec<Line> = pick::heads(&ws.home)
        .into_iter()
        // A chain's links are listed under their chain.
        .filter(|r| r.parent.is_none())
        // As `auto resume` sees it: a run whose process is gone isn't
        // running, whatever its last heartbeat said.
        .map(|mut r| {
            r.status = crate::resume::status_now(&r);
            r
        })
        .filter(|r| !here_only || here.holds(&r.cwd))
        .filter(|r| wanted.is_none() || r.status == wanted)
        .filter(|r| tag.is_none_or(|t| r.tags.iter().any(|x| x == t)))
        .filter(|r| flow.is_none_or(|f| r.flow == f))
        .take(if limit == 0 { usize::MAX } else { limit })
        .map(|head| Line {
            tail: tail_of(ws, &head.id),
            head,
        })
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
        term::dim(
            if here_only || status.is_some() || tag.is_some() || flow.is_some() {
                "no runs match"
            } else {
                "no runs recorded yet — run a flow: auto <flow> -p <file>"
            },
        );
        return Ok(());
    }
    for Line { head: r, tail } in &runs {
        let (mark, label) = match r.status {
            Some(Status::Done) => (term::green("✓"), "done"),
            Some(Status::Error) => (term::red("✗"), "error"),
            Some(Status::Running) => (term::cyan("●"), "running"),
            Some(Status::Interrupted) => {
                (term::paint("◐", term::palette::AMBER, true), "interrupted")
            }
            None => (term::muted("?"), "unknown"),
        };
        let cost = tail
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
        if let Some(e) = tail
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
fn entry(line: &Line) -> serde_json::Value {
    let (r, t) = (&line.head, &line.tail);
    json!({
        "id": r.id,
        "kind": r.kind,
        "flow": r.flow,
        "status": r.status,
        "started_at": r.started_at,
        "finished_at": t.finished_at,
        "cwd": r.cwd,
        "cost_usd": t.usage.cost_usd,
        "units": t.units_total,
        "units_ok": t.units_ok,
        "tags": r.tags,
        "error": t.error,
        "resumed_by": r.resumed_by,
        // As `auto resume` decides: only a run that did work worth keeping,
        // and not one an agent handover continues.
        "resume": (crate::resume::resumable(r) && !crate::resume::suspended(r))
            .then(|| format!("auto resume {}", r.id)),
    })
}
