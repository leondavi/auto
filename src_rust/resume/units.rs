//! Which units of an earlier flow run a resume keeps, which it runs again,
//! and what each redone unit is told about the earlier attempt.

use anyhow::{bail, Context, Result};
use serde_json::Value;

use crate::catalog::{Catalog, Flow};
use crate::compose::{self, RunOptions};
use crate::config::Workspace;
use crate::exec::report::UnitReport;
use crate::exec::{self, UnitSpec};
use crate::history::RunRecord;

/// What a resume does with each unit of the original run.
pub(super) struct Work {
    /// Units that succeeded, kept as recorded (marked `reused`), with their
    /// index in the run.
    pub(super) kept: Vec<(usize, Value)>,
    /// Units to run (or recheck) again.
    pub(super) redo: Vec<Redo>,
    /// Every unit's targets as given, in order.
    pub(super) planned: Vec<Vec<String>>,
}

/// A unit to run again, and what happened to it last time.
pub(super) struct Redo {
    pub(super) spec: UnitSpec,
    pub(super) before: Before,
}

/// What the earlier run left of a unit.
pub(super) enum Before {
    /// It finished, and failed.
    Failed(Box<RecordedUnit>),
    /// It was running when the run was interrupted.
    Interrupted,
    /// The run never got to it.
    NotStarted,
}

pub(super) struct RecordedUnit {
    pub(super) report: UnitReport,
    /// When the unit started and finished (ms since the epoch).
    pub(super) started_at: u64,
    pub(super) finished_at: u64,
}

impl Before {
    pub(super) fn recorded(&self) -> Option<&RecordedUnit> {
        match self {
            Before::Failed(u) => Some(u),
            _ => None,
        }
    }

    /// One line for the terminal: why this unit runs again.
    pub(super) fn why(&self) -> String {
        match self {
            Before::Failed(u) => u.report.failure(),
            Before::Interrupted => "interrupted while it ran".into(),
            Before::NotStarted => "not started before the run stopped".into(),
        }
    }
}

/// Which units to keep and which to run again.
pub(super) fn work_out(record: &RunRecord, flow: &Flow) -> Result<Work> {
    let recorded: Vec<(usize, Value, RecordedUnit)> = record
        .units
        .iter()
        .filter_map(|v| {
            let index = usize::try_from(v.get("index")?.as_u64()?).ok()?;
            let report: UnitReport = serde_json::from_value(v.clone()).ok()?;
            let at = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
            let unit = RecordedUnit {
                started_at: at("started_at"),
                finished_at: at("finished_at"),
                report,
            };
            Some((index, v.clone(), unit))
        })
        .collect();
    let (planned, by_index) = planned_units(record, flow)?;
    let mut work = Work {
        kept: Vec::new(),
        redo: Vec::new(),
        planned: planned.clone(),
    };
    for (index, paths) in planned.into_iter().enumerate() {
        let found = recorded.iter().find(|(i, _, u)| {
            if by_index {
                *i == index
            } else {
                u.report.targets.first() == paths.first()
            }
        });
        let spec = UnitSpec {
            index,
            paths,
            ..UnitSpec::default()
        };
        match found {
            Some((_, value, unit)) if unit.report.ok => {
                let mut value = value.clone();
                value["index"] = Value::from(index);
                value["reused"] = Value::Bool(true);
                work.kept.push((index, value));
            }
            Some((_, _, unit)) => work.redo.push(Redo {
                spec,
                before: Before::Failed(Box::new(RecordedUnit {
                    report: unit.report.clone(),
                    started_at: unit.started_at,
                    finished_at: unit.finished_at,
                })),
            }),
            None => {
                let running = by_index && record.current.iter().any(|l| l.index == index);
                work.redo.push(Redo {
                    spec,
                    before: if running {
                        Before::Interrupted
                    } else {
                        Before::NotStarted
                    },
                });
            }
        }
    }
    Ok(work)
}

/// The run's units: recorded by runs since 0.2.3; for older runs, worked out
/// again from the run's options in its folder (matched by target, and only
/// when the count still matches, so a changed folder isn't mistaken for the
/// original run). The flag says whether recorded units match by index.
fn planned_units(record: &RunRecord, flow: &Flow) -> Result<(Vec<Vec<String>>, bool)> {
    if !record.planned.is_empty() {
        return Ok((record.planned.clone(), true));
    }
    if !record.meta.each {
        return Ok((vec![record.meta.paths.clone()], true));
    }
    let cwd = std::env::current_dir().context("reading current directory")?;
    let patterns = if record.meta.paths.is_empty() {
        &flow.files
    } else {
        &record.meta.paths
    };
    let mut warnings = Vec::new();
    let units: Vec<Vec<String>> = compose::resolve_targets(&cwd, patterns, &mut warnings)?
        .into_iter()
        .map(|t| vec![t.display().to_string()])
        .collect();
    if record.units_total > 0 && units.len() != record.units_total {
        bail!(
            "run {} had {} files, and its patterns now match {} — the files changed since, so run the flow again instead",
            record.id,
            record.units_total,
            units.len()
        );
    }
    Ok((units, false))
}

/// What a redone unit's first attempt is told about the earlier run (the
/// same kind of text a retry gets). `None`: nothing worth saying.
pub(super) fn context(from: &str, before: &Before) -> Option<String> {
    match before {
        Before::Failed(u) => {
            let why = u.report.failure();
            if why.contains("cost limit reached") {
                // The cap was reached before this unit's agent started
                // (`--jobs`, or a unit later in the run): nothing of it was
                // done, so it runs as it would have.
                if u.report.attempts.iter().all(|a| a.steps.is_empty()) {
                    return None;
                }
                return Some(format!(
                    "auto run {from} stopped this work when its cost limit was reached, before it finished. \
                     The files may contain its partial changes."
                ));
            }
            let attempt = u
                .report
                .attempts
                .iter()
                .rev()
                .find(|a| !a.ok && (!a.steps.is_empty() || a.check.is_some()));
            let detail = match attempt {
                Some(a) => exec::attempt_feedback(a),
                None => format!("Reason: {why}"),
            };
            Some(format!(
                "This continues auto run {from}, where this work failed. {detail}"
            ))
        }
        Before::Interrupted => Some(format!(
            "auto run {from} was interrupted (Ctrl+C, a closed terminal or a crash) while doing this work. \
             The files may contain its partial changes."
        )),
        Before::NotStarted => None,
    }
}

/// The notes added to run `record` while it ran (`auto note`), and to the
/// runs it resumed, that were meant for unit `index` (with `paths`): the
/// unit is done again, so they still apply. Oldest first, each once.
pub(super) fn old_notes(
    home: &std::path::Path,
    record: &RunRecord,
    index: usize,
    paths: &[String],
) -> Vec<String> {
    let unit = crate::notes::UnitState {
        unit: index,
        targets: paths.to_vec(),
        ..Default::default()
    };
    let runs = crate::history::runs_dir(home);
    let mut texts: Vec<String> = Vec::new();
    let mut run = Some(record.clone());
    // A resume of a resume: its notes, then its predecessor's (bounded).
    for _ in 0..20 {
        let Some(r) = run.take() else { break };
        // A run that never ended (killed) still has them in its notes file.
        let notes = if r.live_notes.is_empty() {
            crate::notes::store::Store::new(&runs, &r.id)
                .and_then(|s| s.read())
                .map(|f| f.notes)
                .unwrap_or_default()
        } else {
            r.live_notes.clone()
        };
        let mine: Vec<String> = notes
            .iter()
            .filter(|n| n.applies_to(&unit))
            .map(|n| n.text.trim().to_string())
            .filter(|t| !t.is_empty() && !texts.contains(t))
            .collect();
        texts.splice(0..0, mine);
        run = r
            .resumed_from
            .as_deref()
            .and_then(|id| crate::history::get(home, id));
    }
    texts
}

/// Add the earlier runs' notes for a redone unit to what its first
/// attempt is told, under the notes heading.
pub(super) fn with_notes(from: &str, previous: Option<String>, notes: &[String]) -> Option<String> {
    if notes.is_empty() {
        return previous;
    }
    let mut text = previous.unwrap_or_else(|| {
        format!("auto run {from} stopped before it got to this work, so none of it was done yet.")
    });
    text.push_str(&crate::notes::prompt_block(notes));
    Some(text)
}

/// `--continue`: give each redone unit its own conversation back, where the
/// agent can. Returns warnings for the units that start fresh instead.
pub(super) fn conversations(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    base: &RunOptions,
    first: &str,
    redo: &mut [Redo],
) -> Vec<String> {
    let fresh = "starts in a new conversation, with the failure as context";
    if !crate::brands::session::caps(first).resume {
        return vec![format!(
            "--continue: {first} can't reopen a conversation headlessly, so every unit {fresh}"
        )];
    }
    if compose::plan(ws, cat, flow, base).is_ok_and(|p| p.steps.len() > 1) {
        return vec![format!(
            "--continue: {} runs several prompts one after another, so there is no single conversation to reopen; every unit {fresh}",
            flow.name
        )];
    }
    let mut warnings = Vec::new();
    for r in redo.iter_mut() {
        let label = r.spec.paths.join(", ");
        // The conversation of the last attempt that recorded one.
        let session = r.before.recorded().and_then(|u| {
            u.report.attempts.iter().rev().find_map(|a| {
                // The conversation's latest copy: after a hard note the step
                // went on in a new one (a fork), which holds the later work.
                let step = a.steps.iter().rev().find(|s| s.session.is_some())?;
                let id = step.session.clone()?;
                let cost = step.session_cost_usd.or(step.usage.cost_usd);
                // As a retry: only a CLI that exited cleanly is known to
                // have saved the conversation. One stopped at the cost cap
                // (Claude Code exits 1 then) or for a note saved it too:
                // the run itself goes on in it (`live::reopen`).
                let saved =
                    (step.exit_code == Some(0) || step.stopped_for_cost || step.stopped_for_note)
                        && !step.timed_out;
                Some((a.brand.clone(), id, cost, saved))
            })
        });
        match session {
            Some((_, _, _, false)) => warnings.push(format!(
                "--continue: {label}'s agent timed out or exited with an error, so its conversation may not have been saved; it {fresh}"
            )),
            Some((brand, id, cost, true)) if brand == first => {
                r.spec.conversation = Some((brand, id));
                r.spec.conversation_cost = cost;
            }
            Some((brand, _, _, _)) => warnings.push(format!(
                "--continue: {label} last ran with {brand}, not {first}, so it {fresh}"
            )),
            None => warnings.push(format!(
                "--continue: no conversation was recorded for {label}, so it {fresh}"
            )),
        }
    }
    warnings
}
