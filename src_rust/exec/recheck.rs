//! `auto resume --recheck`: someone fixed a failed unit's files by hand, so
//! judge them as they are now, without running an agent.
//!
//! Only what can be judged honestly is judged: the check always runs (when
//! there is one); declared outputs must exist, and if a missing output was
//! the failure, must have been written since; `must_edit` is judged only if
//! an unchanged target was the failure. A unit the agent itself failed
//! (timeout, exit code, `AUTO_FAILED`) has nothing to recheck without a
//! check, and says so instead of passing. A unit no agent ever worked on
//! (never started, interrupted, or failed before its first step) is never
//! passed by a recheck: its files are as they were.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use super::report::{ms, Attempt, UnitReport};
use super::verify::{self, modified_since, run_check, NOT_PRODUCED, UNCHANGED};
use super::{env_for, failed_attempt, UnitSpec};
use crate::catalog::{Catalog, Flow};
use crate::compose::{self, RunOptions};
use crate::config::Workspace;

/// What made a unit's last attempt fail, as far as a recheck cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailedOn {
    /// The check failed.
    Check,
    /// A declared output was missing.
    Outputs,
    /// A `must_edit` flow left every target unchanged.
    Unchanged,
    /// The agent failed, or the unit never finished.
    Agent,
}

impl FailedOn {
    /// Read it from a recorded unit (`None`: it never finished).
    pub fn of(unit: Option<&UnitReport>) -> FailedOn {
        let Some(last) = unit.and_then(|u| u.decisive_attempt()) else {
            return FailedOn::Agent;
        };
        if last.check.as_ref().is_some_and(|c| !c.ok) {
            return FailedOn::Check;
        }
        match last.error.as_deref() {
            Some(e) if e.starts_with(NOT_PRODUCED) => FailedOn::Outputs,
            Some(e) if e.starts_with(UNCHANGED) => FailedOn::Unchanged,
            _ => FailedOn::Agent,
        }
    }
}

/// How a recheck's failure starts when no agent ever worked on the unit.
const NEVER_WORKED: &str = "nothing to recheck: no agent finished a step of this work";

/// Why no agent has worked on a recorded unit yet, if none has: every
/// attempt failed before its first step (a recheck of it counts only if
/// it judged the files: a unit an earlier recheck refused for this reason
/// still has no agent's work).
pub fn never_worked(unit: &UnitReport) -> Option<String> {
    let worked = unit.attempts.iter().any(|a| {
        !a.steps.is_empty()
            || (a.rechecked
                && !a
                    .error
                    .as_deref()
                    .is_some_and(|e| e.starts_with(NEVER_WORKED)))
    });
    (!worked).then(|| "every attempt failed before its first step".to_string())
}

/// One unit to recheck.
pub struct Recheck<'a> {
    pub spec: &'a UnitSpec,
    pub failed_on: FailedOn,
    /// When the failed unit started and finished.
    pub started: SystemTime,
    pub finished: SystemTime,
    /// The agent credited with the unit (the one that last worked on it).
    pub brand: String,
    /// Why no agent ever worked on the unit, when none did (it never
    /// started, was interrupted, or every attempt failed before its first
    /// step): such a unit doesn't pass on a recheck alone.
    pub never_worked: Option<String>,
}

/// Judge one unit's files as they are now. The report's single attempt is
/// marked `rechecked`.
pub fn recheck_unit(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    base: &RunOptions,
    r: &Recheck,
    checks: &[String],
    timeout: Option<Duration>,
) -> UnitReport {
    let begun = Instant::now();
    let report = |targets: Vec<String>, mut attempt: Attempt| {
        attempt.rechecked = true;
        attempt.duration_ms = ms(begun.elapsed());
        let mut unit = UnitReport {
            targets,
            ok: attempt.ok,
            brand: Some(r.brand.clone()).filter(|b| !b.is_empty()),
            duration_ms: ms(begun.elapsed()),
            attempts: vec![attempt],
            ..UnitReport::default()
        };
        unit.reason = (!unit.ok).then(|| unit.failure());
        unit
    };
    let opts = RunOptions {
        paths: r.spec.paths.clone(),
        ..base.clone()
    };
    let plan = match compose::plan(ws, cat, flow, &opts) {
        Ok(plan) => plan,
        Err(e) => {
            return report(
                r.spec.paths.clone(),
                failed_attempt(&r.brand, 1, format!("{e:#}")),
            )
        }
    };
    let targets: Vec<String> = plan
        .targets
        .iter()
        .map(|t| t.display().to_string())
        .collect();
    if let Some(how) = &r.never_worked {
        let why = format!(
            "{NEVER_WORKED} ({how}), so a check passing on the files as they were says nothing about it \
             — resume without --recheck to run the agent"
        );
        return report(targets, failed_attempt(&r.brand, 1, why));
    }
    if r.failed_on == FailedOn::Agent && checks.is_empty() {
        let why = "nothing to recheck: the agent itself didn't finish this work and the flow has no check \
                   — resume without --recheck to run the agent again";
        return report(targets, failed_attempt(&r.brand, 1, why.into()));
    }
    let error = problem(&plan.outputs, &plan.targets, plan.must_edit, r);
    let scratch = super::Scratch::new().ok();
    // As before an agent's check: the earlier attempt's saved output goes
    // first (a check that searches the folder must not find it), and a
    // failing check's whole output is saved for the resume that follows.
    let check = if error.is_none() {
        verify::forget_log(&plan, r.spec.index);
        super::run_checks(checks, |cmd| {
            run_check(cmd, &plan, &env_for(&plan, scratch.as_ref()), timeout)
        })
    } else {
        None
    };
    let check = check.map(|mut c| {
        if let Some(full) = c.full.take().filter(|_| !c.ok) {
            c.log = verify::save_log(&plan, r.spec.index, &full);
        }
        c
    });
    let attempt = Attempt {
        brand: r.brand.clone(),
        attempt: 1,
        ok: error.is_none() && check.as_ref().is_none_or(|c| c.ok),
        error,
        check,
        ..Attempt::default()
    };
    report(targets, attempt)
}

/// What is still wrong with the files, before the check runs.
fn problem(
    outputs: &[PathBuf],
    targets: &[PathBuf],
    must_edit: bool,
    r: &Recheck,
) -> Option<String> {
    let missing: Vec<String> = outputs
        .iter()
        .filter(|p| {
            !p.exists()
                || (r.failed_on == FailedOn::Outputs
                    && !modified_since(std::slice::from_ref(*p), r.finished))
        })
        .map(|p| p.display().to_string())
        .collect();
    if !missing.is_empty() {
        return Some(format!("{NOT_PRODUCED}: {}", missing.join(", ")));
    }
    if r.failed_on == FailedOn::Unchanged
        && must_edit
        && !targets.is_empty()
        && !modified_since(targets, r.started)
    {
        return Some(format!(
            "{UNCHANGED} — this flow edits its targets in place, and none changed since the failed attempt started"
        ));
    }
    None
}
