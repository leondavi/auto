//! One agent step: starting the agent's CLI for a request, continuing
//! after a hard note or a raised cost cap, and the step's report.

use super::*;

/// The agent of an attempt, and where and how it runs.
pub(super) struct Agent<'a> {
    pub(super) brand: &'a dyn Brand,
    pub(super) executable: &'a std::path::Path,
    pub(super) env: &'a [(String, String)],
    /// Variables removed from the agent's environment.
    pub(super) unset: &'static [&'static str],
    pub(super) workdir: &'a std::path::Path,
}

/// The conversation a step runs in: as wanted, with the id auto chooses
/// where the CLI lets it (custom agents have no conversations to manage).
pub(super) fn pick_session(
    brand: &dyn Brand,
    wanted: &brands::session::Session,
) -> brands::session::Session {
    if brand.is_custom() {
        wanted.clone()
    } else {
        brands::session::choose_id(brand.id(), wanted)
    }
}

/// The cost cap's word before a paid step.
pub(super) fn admit(ctx: &Ctx) -> std::result::Result<(), String> {
    match &ctx.budget {
        Some(b) => b.admit(&ctx.print_lock),
        None => Ok(()),
    }
}

/// Count a finished step's cost against the run's cap. A step of an agent
/// that reports its cost but was stopped before it could (timed out, or
/// killed by a signal) cost an unknown amount up to the in-step cap it was
/// given (`given`): it is counted as that much, so a retry isn't handed
/// the whole cap again as if nothing had been spent. A CLI that never got
/// to start, or ended by itself without a cost, spent nothing to count.
pub(super) fn count_cost(
    b: &budget::Budget,
    brand: &dyn Brand,
    report: &StepReport,
    given: Option<f64>,
) {
    if report.usage.cost_usd.is_some() || !brand.reports_cost() {
        b.add(&report.usage, brand.id());
        return;
    }
    let killed = report.timed_out || (report.exit_code.is_none() && !not_started(report));
    if killed && !report.stopped_for_note {
        b.charge_unreported(brand.id(), given, report.timed_out);
    }
}

/// How a step whose agent's CLI couldn't be started says so.
pub(super) const NOT_STARTED: &str = "could not start the agent:";

/// The step's agent can't run here: its CLI couldn't be started, or it
/// refused to start in this folder ([`brands::CANT_START`]). A setup
/// problem every retry would hit, not the task.
pub(super) fn cant_start(s: &StepReport) -> bool {
    not_started(s)
        || s.error
            .as_deref()
            .is_some_and(|e| e.starts_with(brands::CANT_START))
}

/// The step's agent's account reached a usage limit: every retry with
/// that agent fails the same way until the limit resets.
pub(super) fn out_of_usage(s: &StepReport) -> bool {
    s.error
        .as_deref()
        .is_some_and(|e| e.starts_with(verify::USAGE_LIMIT))
}

/// The step never ran: its agent's CLI couldn't be started.
pub(super) fn not_started(s: &StepReport) -> bool {
    s.exit_code.is_none()
        && !s.timed_out
        && s.error
            .as_deref()
            .is_some_and(|e| e.starts_with(NOT_STARTED))
}

/// What is left of the run's cost cap, for an agent CLI that can stop
/// itself there (Claude Code's `--max-budget-usd`).
pub(super) fn in_step_cap(ctx: &Ctx, brand: &dyn Brand) -> Option<f64> {
    ctx.budget
        .as_ref()
        .filter(|_| brand.caps_cost_in_step())
        .map(|b| b.remaining())
}

/// Run one agent step and report it: its output, usage, conversation and
/// the model it was asked to use. A hard note can stop it
/// (`stopped_for_note`).
pub(super) fn run_step(
    ctx: &Ctx,
    a: &Agent,
    req: &AgentRequest,
    label: &str,
    unit: usize,
) -> StepReport {
    let settings = ctx.ws.config.brand(a.brand.id());
    let assigned = brands::session::known_id(&req.session);
    let inv = a.brand.invocation(req, &settings);
    let stop = ctx
        .notes
        .as_ref()
        .filter(|n| n.allowed())
        .map(|n| move || n.stop_requested(unit));
    let stop: Option<process::StopCheck> = stop.as_ref().map(|f| f as process::StopCheck);
    let result = process::run_unset(
        a.executable,
        &inv,
        a.workdir,
        a.env,
        a.unset,
        ctx.output,
        ctx.timeout,
        stop,
    );
    match result {
        Ok(r) => {
            let mut rep = step_report(a.brand, label, r);
            // Reported id first (a fork gets a new one), else the one we chose.
            let id = rep.session.take().or(assigned);
            rep.resume = id.as_ref().and_then(|id| {
                brands::session::resume_line(a.brand.id(), id, &a.workdir.display().to_string())
            });
            rep.session = id;
            rep.model.clone_from(&req.model);
            rep
        }
        Err(e) => StepReport {
            label: label.to_string(),
            error: Some(format!("{NOT_STARTED} {e:#}")),
            model: req.model.clone(),
            ..StepReport::default()
        },
    }
}

/// A hard note stopped the step: the request that continues it, with the
/// note. The same conversation where the agent can reopen it; otherwise a
/// fresh start, told it was stopped partway.
pub(super) fn continue_after_stop(
    ctx: &Ctx,
    brand: &dyn Brand,
    req: &AgentRequest,
    base_prompt: &str,
    stopped: &StepReport,
    unit: usize,
) -> AgentRequest {
    let reopen = live::reopen(brand, stopped);
    let how = if reopen.is_some() {
        "stopped the agent and continued its conversation"
    } else {
        "stopped the agent and started the step again"
    };
    let texts = ctx
        .notes
        .as_ref()
        .map(|n| n.at_pause(unit, how, reopen.is_none()))
        .unwrap_or_default();
    if !ctx.quiet {
        let _guard = ctx.print_lock.lock().unwrap_or_else(|e| e.into_inner());
        eprintln!(
            "{} {}",
            term::accent("◆"),
            term::muted(&format!("{} stopped for a note: {how}", brand.id()))
        );
    }
    match reopen {
        Some(session) => AgentRequest {
            prompt: live::resumed_prompt(&texts),
            session: pick_session(brand, &session),
            ..req.clone()
        },
        None => AgentRequest {
            prompt: {
                let mut p = live::fresh_prompt(base_prompt, &texts);
                if req.prompt.contains(live::HOOKS_EXPLAINED) {
                    p.push_str(live::HOOKS_EXPLAINED);
                }
                p
            },
            session: pick_session(brand, &brands::session::Session::New),
            ..req.clone()
        },
    }
}

/// Print a warning once per run (not once per unit).
pub(super) fn warn_once(ctx: &Ctx, w: String) {
    if ctx.quiet {
        return;
    }
    let mut warned = ctx.warned.lock().unwrap_or_else(|e| e.into_inner());
    if !warned.contains(&w) {
        let _guard = ctx.print_lock.lock().unwrap_or_else(|e| e.into_inner());
        term::warn(&w);
        warned.push(w);
    }
}

pub(super) fn step_report(brand: &dyn Brand, label: &str, r: ProcessResult) -> StepReport {
    let parsed = Some(brand.parse_output(&r.stdout));
    // The agent can fail a step itself: "AUTO_FAILED: <reason>".
    let declared = parsed.as_ref().and_then(|p| declared_failure(&p.text));
    // The CLI's result says it ended in an error (Claude Code's `is_error`:
    // out of turns, an API error), even with exit code 0.
    let reported_error = r.success
        && parsed
            .as_ref()
            .is_some_and(|p| p.is_error && !p.budget_stop);
    let error = if r.stopped {
        None
    } else if let (true, Some(reason)) = (r.success, &declared) {
        Some(format!("agent reported failure: {reason}"))
    } else if reported_error {
        let text = parsed.as_ref().map(|p| p.text.as_str()).unwrap_or_default();
        Some(
            verify::usage_limit(&r.stdout, &r.stderr, Some(text)).unwrap_or_else(|| {
                format!(
                    "{} ended its run with an error: {}",
                    brand.display_name(),
                    process::tail(text, 300)
                )
            }),
        )
    } else if r.success {
        None
    } else if parsed.as_ref().is_some_and(|p| p.budget_stop) {
        Some("stopped at the run's cost cap (--max-cost)".into())
    } else if r.timed_out {
        Some("timed out".into())
    } else if let Some(why) = brand.refused_to_start(&r.stdout, &r.stderr) {
        // Its setup, not the task: not retried (see `run_unit`).
        Some(format!("{}: {why}", brands::CANT_START))
    } else if let Some(why) = verify::usage_limit(
        &r.stdout,
        &r.stderr,
        parsed.as_ref().map(|p| p.text.as_str()),
    ) {
        // The account, not the task: say so, and what to do.
        Some(why)
    } else {
        let detail = if r.stderr.trim().is_empty() {
            process::tail(&r.stdout, 300)
        } else {
            process::tail(&r.stderr, 300)
        };
        Some(match r.exit_code {
            Some(code) if detail.is_empty() => format!("exit code {code}"),
            Some(code) => format!("exit code {code}: {detail}"),
            None => process::signal_reason(r.signal),
        })
    };
    StepReport {
        label: label.to_string(),
        ok: r.success && declared.is_none() && !reported_error,
        stopped_for_note: r.stopped,
        stopped_for_cost: !r.stopped && parsed.as_ref().is_some_and(|p| p.budget_stop),
        exit_code: r.exit_code,
        timed_out: r.timed_out,
        duration_ms: ms(r.duration),
        usage: parsed.as_ref().map(|p| p.usage).unwrap_or_default(),
        session: parsed.as_ref().and_then(|p| p.session_id.clone()),
        session_cost_usd: None,
        // Every agent's tokens: `charge_own_share` takes this step's share.
        session_tokens: parsed.as_ref().and_then(|p| p.all_agents),
        resume: None,
        model: None,
        denied: parsed
            .as_ref()
            .map(|p| p.denied.clone())
            .unwrap_or_default(),
        // A stopped agent has no final message (only partial output).
        output: parsed.filter(|_| !r.stopped).map(|p| p.text),
        error,
    }
}
