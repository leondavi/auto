//! One unit of work: its attempts through the brand chain, retries with
//! back-off (in the failed attempt's conversation when the agent keeps
//! it), cost-cap continuations, and each attempt's steps and checks.

use super::*;

/// Run one unit through the brand chain with retries.
pub(super) fn run_unit(ctx: &Ctx, spec: &UnitSpec, total: usize) -> UnitReport {
    let started = Instant::now();
    let mut attempts: Vec<Attempt> = Vec::new();
    let mut targets = Vec::new();
    let paths = spec.paths.clone();
    let index = spec.index + 1;
    let label = unit_label(ctx.flow, &paths);
    let unit_started = std::time::SystemTime::now();
    let mut baseline: Option<Vec<(PathBuf, u64)>> = None;
    // Read-only folders auto checks itself after each attempt, as they
    // were when the unit started (taken once, when an agent first needs it).
    let mut sealed: Vec<crate::tree::Seal> = Vec::new();
    // A conversation an earlier run recorded: what it had cost then.
    // The plan step the last attempt started at (a retry of a multi-step
    // flow starts where it failed).
    let mut last_from = 0;
    let mut counted: Vec<(String, Usage)> = spec
        .conversation
        .as_ref()
        .zip(spec.conversation_cost)
        .map(|((_, id), cost)| {
            let spent = Usage {
                cost_usd: Some(cost),
                ..Usage::default()
            };
            (id.clone(), spent)
        })
        .into_iter()
        .collect();

    for brand_id in &ctx.chain {
        let Some(brand) = brands::find(&ctx.ws.config, brand_id) else {
            continue;
        };
        let settings = ctx.ws.config.brand(brand.id());
        let program = brands::binary_for(brand.as_ref(), &settings);
        let Some(executable) = scan::locate(&program) else {
            attempts.push(failed_attempt(
                brand_id,
                1,
                format!("'{program}' is not installed"),
            ));
            continue;
        };
        let opts = RunOptions {
            paths: paths.clone(),
            brand: Some(brand_id.clone()),
            // `--model` names the main agent's model: a fallback agent uses
            // its own (`compose::plan` does the same for the flow's model).
            model: ctx.base.model.clone().filter(|_| brand_id == &ctx.chain[0]),
            // So are the arguments after `--`: another agent's CLI would
            // reject them.
            passthrough: if brand_id == &ctx.chain[0] {
                ctx.base.passthrough.clone()
            } else {
                Vec::new()
            },
            ..ctx.base.clone()
        };
        let plan = match compose::plan(ctx.ws, ctx.cat, ctx.flow, &opts) {
            Ok(plan) => plan,
            // Composition errors (missing target, unknown prompt) are not
            // brand-specific: another brand would fail the same way.
            Err(e) => {
                attempts.push(failed_attempt(brand_id, 1, format!("{e:#}")));
                break;
            }
        };
        // A chain link that continues the previous link's conversation: an
        // attempt that starts a new one instead (a fallback agent, a fresh
        // retry) gets the link's own prompt and skills, not the line saying
        // it already has the earlier work.
        let fresh_plan = ctx.base.continues.as_ref().and_then(|_| {
            let own = RunOptions {
                continues: None,
                ..opts.clone()
            };
            compose::plan(ctx.ws, ctx.cat, ctx.flow, &own).ok()
        });
        // Whether the conversation the next attempt resumes is that one.
        let mut threaded = false;
        targets = plan
            .targets
            .iter()
            .map(|t| t.display().to_string())
            .collect();
        if plan.must_edit && baseline.is_none() {
            baseline = Some(fingerprint(&plan.targets));
        }
        let guarded = guarded_dirs(&plan);
        let unsealed: Vec<PathBuf> = guarded
            .iter()
            .filter(|d| !sealed.iter().any(|s| &s.dir == *d))
            .cloned()
            .collect();
        for seal in crate::tree::seal(&unsealed) {
            if seal.capped {
                warn_once(
                    ctx,
                    format!(
                        "{} holds more than {} files: auto checks only the first {} for changes after each step",
                        seal.dir.display(),
                        seal.limit(),
                        seal.limit()
                    ),
                );
            }
            sealed.push(seal);
        }
        // A streamed run shows the plan's warnings in its header; a captured
        // one (or a fallback agent) must still say which read-only folders
        // aren't enforced, and what else this agent can't do of the run.
        if ctx.output != Output::Tee || brand_id != &ctx.chain[0] {
            if let Some(w) = unenforced_warning(&plan) {
                warn_once(ctx, w);
            }
            for w in &plan.gaps {
                warn_once(ctx, w.clone());
            }
        }
        // The run's cap can't count this agent's steps: said now, once (the
        // cap may come from elsewhere than the plan knows, a chain's link).
        if let Some(b) = &ctx.budget {
            if let Some(w) = compose::cost_gap(brand.as_ref()) {
                warn_once(ctx, w);
            }
            if !brand.reports_cost() && !ctx.quiet {
                b.said_unpriced(brand.id());
            }
        }
        let hooks = live::gets_hooks(brand.as_ref(), &plan, ctx.notes.as_ref());
        if let Some(n) = ctx.notes.as_ref().filter(|n| n.allowed()) {
            n.unit_started(spec.index, &label, &plan.targets);
            if brand.id() == "claude" && live::own_settings(&plan) {
                warn_once(ctx, live::OWN_SETTINGS.to_string());
            }
        }

        for attempt in 1..=ctx.retries + 1 {
            ctx.observer.attempt_started(index - 1, brand_id, attempt);
            if let Some(n) = &ctx.notes {
                n.attempt_started(spec.index, brand_id, hooks);
            }
            if total > 1 || attempt > 1 || brand_id != &ctx.chain[0] {
                progress(ctx, index, total, &label, brand_id, attempt);
            } else if ctx.output == Output::Tee {
                term::plan_header(&plan);
            }
            // A retry (or a fallback agent) is told what went wrong before;
            // the first attempt of a resumed unit, what went wrong last run.
            let previous = attempts
                .iter()
                .rev()
                .find(|a| !a.ok && !a.steps.is_empty())
                .map(verify::attempt_feedback)
                .or_else(|| spec.previous.clone());
            // A retry with the same agent of a multi-step (`sequential`)
            // flow starts at the step that failed, or at the last step when
            // every step succeeded and what came after (the check, an
            // output) failed: the earlier steps' work is in the files.
            let from = attempts
                .last()
                .filter(|a| &a.brand == brand_id)
                .map_or(0, |a| restart_at(a, last_from, plan.steps.len()));
            // `auto resume --continue`: back into the unit's own conversation,
            // once, with the agent it belongs to.
            let conversation = spec
                .conversation
                .as_ref()
                .filter(|(b, _)| b == brand_id && attempt == 1 && attempts.is_empty())
                .map(|(_, id)| brands::session::Session::Resume {
                    id: id.clone(),
                    fork: brands::session::caps(brand_id).fork,
                    into: None,
                })
                // A resumed unit's conversation already holds the task: like
                // a retry, it is sent only what went wrong (a chain link that
                // continues the previous link's conversation has no
                // `previous`, and gets its own prompt).
                .map(|c| (c, spec.previous.is_some()))
                // A retry goes back into the conversation of the step it
                // starts at: the failed attempt's last step is that step.
                .or_else(|| {
                    retry_session(attempts.last(), brand.as_ref(), plan.retry_fresh)
                        .map(|c| (c, true))
                });
            let (conversation, retry_in_conversation) = match conversation {
                Some((c, r)) => (Some(c), r),
                None => (None, false),
            };
            // Into the continued conversation (or a retry back into it):
            // the continuing plan; a new conversation: the link's own.
            threaded = match &conversation {
                Some(_) if !retry_in_conversation => true,
                Some(_) => threaded,
                None => false,
            };
            let plan = if threaded {
                &plan
            } else {
                fresh_plan.as_ref().unwrap_or(&plan)
            };
            let seals: Vec<&crate::tree::Seal> =
                sealed.iter().filter(|s| guarded.contains(&s.dir)).collect();
            let result = run_attempt(
                ctx,
                brand.as_ref(),
                &executable,
                plan,
                &Try {
                    unit: spec.index,
                    label: &label,
                    attempt,
                    from,
                    previous: previous.as_deref(),
                    conversation,
                    retry_in_conversation,
                    counted: &counted,
                    hooks,
                    unit_started,
                    baseline: baseline.as_deref(),
                    seals: &seals,
                },
            );
            let ok = result.ok;
            // A changed read-only folder can't be undone by trying again.
            let sealed_broken = !result.read_only_changed.is_empty();
            // An agent whose CLI can't be started at all, refuses to start
            // in this folder, or whose account reached a usage limit, fails
            // the same way on every retry: on to the fallback agent, if
            // there is one.
            let cant_start = result
                .steps
                .iter()
                .any(|s| cant_start(s) || out_of_usage(s));
            counted.extend(conversation_costs(&result.steps));
            last_from = from;
            attempts.push(result);
            if ok {
                return finish(
                    ctx,
                    targets,
                    Some(brand_id.clone()),
                    attempts,
                    started,
                    &label,
                );
            }
            // Out of budget, or a read-only folder changed: no retries, no
            // fallback agents.
            if sealed_broken || ctx.budget.as_ref().is_some_and(|b| b.stopped()) {
                let last = attempts.last().map(|a| a.brand.clone());
                return finish(ctx, targets, last, attempts, started, &label);
            }
            if cant_start {
                break;
            }
            // The folders passed; what the check wrote there since (a test
            // run's caches) is not the next attempt's doing.
            for s in sealed.iter_mut().filter(|s| guarded.contains(&s.dir)) {
                s.retake();
            }
            if attempt <= ctx.retries {
                let delay = ctx.retry_delay * 2u32.saturating_pow(attempt - 1);
                thread::sleep(delay.min(Duration::from_secs(30)));
            }
        }
    }
    let last = attempts.last().map(|a| a.brand.clone());
    finish(ctx, targets, last, attempts, started, &label)
}

/// The plan step a retry of `failed` (which started at step `from`) starts
/// at: the step it failed in, or the last step when every step succeeded
/// and what came after them failed. Steps continued after a note or the
/// cost cap count once.
pub(super) fn restart_at(failed: &Attempt, from: usize, steps: usize) -> usize {
    let finished = |s: &&StepReport| !s.stopped_for_note && !s.stopped_for_cost;
    let done = failed.steps.iter().filter(finished).count();
    // The step it was in: the last one that finished, or one it was
    // stopped in and never finished.
    let at = match failed.steps.last() {
        Some(last) if finished(&last) => from + done.saturating_sub(1),
        _ => from + done,
    };
    at.min(steps.saturating_sub(1))
}

/// The conversation a retry goes back into: the failed attempt's own, with
/// the same agent, so the retry keeps what it already read and tried (and,
/// for Claude Code, its cached context) instead of starting again. Claude
/// Code resumes into a copy (`--fork-session`); Gemini CLI, Copilot CLI and
/// Codex continue the conversation itself. Not for a custom agent (auto
/// can't resume it), a fallback agent (another CLI), an attempt whose agent
/// didn't finish its turn, or a flow with `"retry": "fresh"` — except
/// when only the findings block (KAT) was missing or refused: the work is
/// done, so that retry always goes back in.
pub(super) fn retry_session(
    last: Option<&report::Attempt>,
    brand: &dyn Brand,
    fresh: bool,
) -> Option<brands::session::Session> {
    let a = last?;
    let brand_id = brand.id();
    let caps = brands::session::caps(brand_id);
    if a.brand != brand_id || brand.is_custom() || !caps.resume {
        return None;
    }
    let gate_only = a.check.is_none()
        && a.steps
            .iter()
            .filter(|s| !s.stopped_for_note && !s.stopped_for_cost)
            .all(|s| s.ok)
        && a.error
            .as_deref()
            .is_some_and(|e| e.starts_with(FINDINGS_REFUSED));
    if fresh && !gate_only {
        return None;
    }
    // The agent finished its turn (its CLI exited cleanly, even if the
    // agent then failed the step itself): its conversation was saved. A CLI
    // that crashed, timed out or hit a usage limit may have saved none, and
    // resuming a conversation that doesn't exist fails every retry.
    let last_step = a.steps.last()?;
    if last_step.exit_code != Some(0) || last_step.timed_out {
        return None;
    }
    let id = last_step.session.clone()?;
    Some(brands::session::Session::Resume {
        id,
        fork: caps.fork,
        into: None,
    })
}

/// A step that continued a conversation is charged only for what it added:
/// Claude Code reports a resumed conversation's cost, and every agent's
/// tokens (`modelUsage`), including the conversation it continued, which
/// auto already counted. Remembers the conversation's new totals for the
/// steps after it. Its main agent's own tokens (`usage`) are the step's
/// alone: they stand in when what was counted before isn't known.
pub(super) fn charge_own_share(
    report: &mut StepReport,
    session: &brands::session::Session,
    counted: &mut Vec<(String, Usage)>,
) {
    use brands::session::Session;
    let continued = match session {
        Session::Resume { id, .. } => Some(id.as_str()),
        _ => None,
    };
    let before =
        continued.and_then(|id| counted.iter().rev().find(|(s, _)| s == id).map(|(_, c)| *c));
    if let (Some(total), Some(before)) = (report.usage.cost_usd, before.and_then(|b| b.cost_usd)) {
        report.session_cost_usd = Some(total);
        // A total below what was counted can't include it: then it is the
        // step's own (never charge a step nothing because of it).
        report.usage.cost_usd = Some(if total >= before {
            total - before
        } else {
            total
        });
    } else if report.usage.cost_usd.is_none() && report.session.is_some() {
        // A step that printed no cost (stopped by a hard note, timed out)
        // still carries its conversation's counted total forward, so the
        // fork after it isn't charged the whole conversation again.
        report.session_cost_usd = before.and_then(|b| b.cost_usd);
    }
    let resumed = matches!(session, Session::Resume { .. } | Session::Last { .. });
    match report.session_tokens.take() {
        // A new conversation: every agent's tokens are the step's own.
        Some(all) if !resumed => report.usage = report.usage.with_tokens(all),
        Some(all) => {
            let before = before.map(Usage::tokens).filter(|b| !b.is_empty());
            if let Some(own) = before.and_then(|b| all.tokens_since(b)) {
                report.usage = report.usage.with_tokens(own);
            }
            report.session_tokens = Some(all);
        }
        None if report.usage.tokens().is_empty() && report.session.is_some() => {
            report.session_tokens = before.map(Usage::tokens).filter(|b| !b.is_empty());
        }
        None => {}
    }
    counted.extend(conversation_costs(std::slice::from_ref(report)));
}

/// Each step's conversation and what it had used in all, as reported: its
/// cost, and its tokens where they are known to be the conversation's.
pub(super) fn conversation_costs(steps: &[StepReport]) -> Vec<(String, Usage)> {
    steps
        .iter()
        .filter_map(|s| {
            let cost = s.session_cost_usd.or(s.usage.cost_usd);
            let tokens = s.session_tokens.unwrap_or_else(|| s.usage.tokens());
            let spent = Usage {
                cost_usd: cost,
                ..tokens
            };
            Some((s.session.clone()?, spent)).filter(|_| !spent.is_empty())
        })
        .collect()
}

/// The prompt of a retry that goes back into the failed attempt's
/// conversation: the agent already has the task, so only what went wrong.
pub(super) fn retry_prompt(feedback: &str) -> String {
    format!(
        "# The previous attempt failed\n\n{feedback}\n\nYour changes from that attempt may still be in the files. \
         Inspect them and fix what failed rather than starting over, then finish the task as it was asked \
         (including how your reply must end).\n"
    )
}

/// The prompt that continues a step its agent's CLI stopped at the cost cap,
/// while the run still has money left.
pub(super) const COST_CAP_RAISED: &str = "You were stopped partway because you reached the cost limit set for this step. You may go on: \
     carry on with the task where you left off (check the files first: your last change may be partial).\n";

/// How many times one step goes on after its agent's CLI stopped it at the
/// cost cap, before the run is stopped.
pub(super) const MAX_COST_CONTINUATIONS: u32 = 3;

/// How a refused findings block (KAT) starts the attempt's error.
pub const FINDINGS_REFUSED: &str = "findings refused (kat):";

/// One try of the whole plan with one brand: every step, then the check.
pub(super) fn run_attempt(
    ctx: &Ctx,
    brand: &dyn Brand,
    executable: &std::path::Path,
    plan: &Plan,
    t: &Try,
) -> Attempt {
    let attempt = t.attempt;
    let started = Instant::now();
    let structured = ctx.output == Output::Capture && brand.supports_structured();
    let scratch = match Scratch::new() {
        Ok(s) => s,
        Err(e) => return failed_attempt(brand.id(), attempt, format!("{e:#}")),
    };
    let mut env = env_for(plan, Some(&scratch));
    if let Some(n) = &ctx.notes {
        env.extend(n.env());
    }
    // New output folders (granted to the agent while planning) are created
    // now, so a dry run never touches the disk.
    for dir in &plan.create_dirs {
        if let Err(e) = std::fs::create_dir_all(dir) {
            let why = format!("could not create the output folder {}: {e}", dir.display());
            return failed_attempt(brand.id(), attempt, why);
        }
    }
    // For flows that edit in place: remember what the targets looked like.
    let before = plan.must_edit.then(|| {
        t.baseline
            .map_or_else(|| fingerprint(&plan.targets), <[_]>::to_vec)
    });
    let mut steps = Vec::new();
    let mut counted = t.counted.to_vec();
    for (i, step) in plan.steps.iter().enumerate().skip(t.from) {
        if ctx.output == Output::Tee {
            term::step_banner(i + 1, plan.steps.len(), &step.label);
        }
        let system_file = match &step.request.system {
            Some(text) => match scratch.write(&format!("skills-{}.md", i + 1), text) {
                Ok(p) => Some(p),
                Err(e) => return failed_attempt(brand.id(), attempt, format!("{e:#}")),
            },
            None => None,
        };
        // What went wrong goes to the step the attempt starts at; the
        // steps after it get their own prompts.
        let base_prompt = match t.previous.filter(|_| i == t.from) {
            Some(feedback) if t.retry_in_conversation => retry_prompt(feedback),
            Some(feedback) => format!(
                "{}\n\n# The previous attempt failed\n\n{feedback}\n\nThe files may already contain that attempt's changes. \
                 Inspect them and fix what failed rather than starting over.\n",
                step.request.prompt.trim_end()
            ),
            None => step.request.prompt.clone(),
        };
        // A cost cap is checked before every paid step (before notes are
        // handed over: a step the cap refuses never gets them).
        if let Err(why) = admit(ctx) {
            // Keep the steps that already ran: their cost is real.
            return Attempt {
                steps,
                ..failed_attempt(brand.id(), attempt, why)
            };
        }
        // auto chooses the conversation's id where the CLI lets it (a new
        // one, or a fork's copy), so the run can always print how to get back in.
        let wanted = match &t.conversation {
            Some(c) if i == t.from => c.clone(),
            _ => step.request.session.clone(),
        };
        // Into the previous chain link's conversation (not a retry into
        // this unit's own): it already holds what auto told that link.
        let continues_link = i == 0
            && t.conversation.is_some()
            && !t.retry_in_conversation
            && ctx.base.continues.is_some();
        // A natural pause: notes added so far go with the prompt; all of
        // them into a new conversation, else only those it hasn't had.
        let mut prompt = base_prompt.clone();
        if let Some(n) = &ctx.notes {
            let how = live::pause_how(t.label, plan, i, &step.label, attempt);
            let texts = if continues_link {
                n.at_pause_continuing(t.unit, &how)
            } else {
                let new = matches!(
                    wanted,
                    brands::session::Session::New | brands::session::Session::Assign(_)
                );
                n.at_pause(t.unit, &how, new)
            };
            if !texts.is_empty() {
                prompt.push_str(&crate::notes::prompt_block(&texts));
            }
        }
        let mut req = AgentRequest {
            system_file,
            structured,
            prompt,
            session: pick_session(brand, &wanted),
            ..step.request.clone()
        };
        if let Some(json) = ctx.notes.as_ref().filter(|_| t.hooks) {
            if let Some(json) = json.hook_settings(t.unit) {
                live::add_hooks(&mut req, json);
                // A retry in the same conversation was told this already,
                // and so was a conversation an earlier link's hooks reached.
                let told =
                    (t.retry_in_conversation && i == t.from) || (continues_link && plan.notes_told);
                if !told {
                    req.prompt.push_str(live::HOOKS_EXPLAINED);
                }
            }
        }
        let agent = Agent {
            brand,
            executable,
            env: &env,
            unset: identity_env(brand.id()),
            workdir: &plan.workdir,
        };
        req.max_budget_usd = in_step_cap(ctx, brand);
        let mut report = run_step(ctx, &agent, &req, &step.label, t.unit);
        charge_own_share(&mut report, &req.session, &mut counted);
        // A hard note stopped the agent: continue the same step with it.
        // The agent's CLI stopped itself at the cost cap: once the cap is
        // raised (a person at the terminal), continue the same conversation.
        let mut cost_stops = 0;
        while report.stopped_for_note || report.stopped_for_cost {
            // A step a note stopped prints no cost: that is no reason to
            // say the agent never reports one.
            if let Some(b) = ctx
                .budget
                .as_ref()
                .filter(|_| report.usage.cost_usd.is_some() || !report.stopped_for_note)
            {
                count_cost(b, brand, &report, req.max_budget_usd);
            }
            let cost_stop = report.stopped_for_cost;
            let reopen = live::reopen(brand, &report);
            if cost_stop {
                cost_stops += 1;
                // A guard, not the expected path: Claude Code 2.1.319's
                // `--max-budget-usd` counts only the new process's own spend
                // (a resumed $0.0012 conversation with a $0.0013 cap went on
                // to $0.00206), so a continuation is not stopped at once.
                if cost_stops > MAX_COST_CONTINUATIONS {
                    steps.push(report);
                    if let Some(b) = &ctx.budget {
                        b.stop();
                    }
                    let why = format!(
                        "cost limit reached: {} stopped at the cost cap {cost_stops} times in one step (continued {MAX_COST_CONTINUATIONS} times)",
                        brand.id()
                    );
                    return Attempt {
                        steps,
                        ..failed_attempt(brand.id(), attempt, why)
                    };
                }
                // Money left (the cap was raised, or the agent stopped a little
                // under it, or another unit raised it): go on in the same
                // conversation, given what is left now.
                let admitted = admit(ctx);
                steps.push(report);
                let session = match (admitted, reopen) {
                    (Ok(()), Some(session)) => session,
                    (Err(why), _) => {
                        return Attempt {
                            steps,
                            ..failed_attempt(brand.id(), attempt, why)
                        }
                    }
                    // No conversation to go back to: stop the run like a
                    // reached cap, so no retry or fallback agent runs on
                    // without a limit inside its steps.
                    (Ok(()), None) => {
                        if let Some(b) = &ctx.budget {
                            b.stop();
                        }
                        let why = format!(
                            "cost limit reached: {} stopped at the run's cost cap (--max-cost) partway through the step, and its conversation can't be continued",
                            brand.id()
                        );
                        return Attempt {
                            steps,
                            ..failed_attempt(brand.id(), attempt, why)
                        };
                    }
                };
                req = AgentRequest {
                    prompt: COST_CAP_RAISED.to_string(),
                    session: pick_session(brand, &session),
                    ..req
                };
            } else {
                req = continue_after_stop(ctx, brand, &req, &base_prompt, &report, t.unit);
                steps.push(report);
                if let Err(why) = admit(ctx) {
                    return Attempt {
                        steps,
                        ..failed_attempt(brand.id(), attempt, why)
                    };
                }
            }
            req.max_budget_usd = in_step_cap(ctx, brand);
            report = run_step(ctx, &agent, &req, &step.label, t.unit);
            charge_own_share(&mut report, &req.session, &mut counted);
        }
        // A headless agent can't ask for approval: say what it was refused,
        // even when it worked around it and the step looks fine.
        if !report.denied.is_empty() && !ctx.quiet {
            let _guard = ctx.print_lock.lock().unwrap_or_else(|e| e.into_inner());
            eprintln!(
                "{}",
                denied::warning(&report.denied, &ctx.flow.allow_commands)
            );
        }
        if let Some(b) = &ctx.budget {
            count_cost(b, brand, &report, req.max_budget_usd);
        }
        let ok = report.ok;
        steps.push(report);
        if !ok {
            break;
        }
    }
    // A step stopped for a note was continued, not failed.
    let steps_ok = steps
        .iter()
        .filter(|s| !s.stopped_for_note && !s.stopped_for_cost)
        .all(|s| s.ok);
    // Declared outputs must exist and have been written during this unit's
    // attempts: "ok, but nothing produced" is a failure.
    let missing: Vec<String> = if steps_ok {
        missing_outputs(plan, t.unit_started)
    } else {
        Vec::new()
    };
    let mut error =
        (!missing.is_empty()).then(|| format!("{NOT_PRODUCED}: {}", missing.join(", ")));
    // A read-only folder the agent's CLI can't protect: checked whether the
    // steps succeeded or not, since a change is there either way.
    let runs = crate::history::runs_dir(&ctx.ws.home);
    let own = [runs.as_path(), scratch.0.as_path()];
    let (read_only_error, read_only_changed) =
        read_only_changed(t.seals, plan, brand.display_name(), &own).unzip();
    if let Some(why) = read_only_error {
        // Each unit's folders are compared with how they were when it
        // started: with units running side by side, the change may be
        // another unit's.
        error = Some(if ctx.parallel {
            format!("{why} (with --jobs, another unit running at the same time may have made it)")
        } else {
            why
        });
    }
    // The final reply must pass its gate (a KAT packet, say), like an output.
    if let (true, None, Some(gate)) = (steps_ok, &error, &ctx.reply_gate) {
        let reply = steps
            .iter()
            .rev()
            .find_map(|s| s.output.as_deref())
            .unwrap_or_default();
        if let Err(why) = (gate.0)(reply) {
            error = Some(why);
        }
    }
    // "Ok" with every target untouched is not ok for a flow that edits in place.
    if let (true, Some(before)) = (steps_ok && error.is_none(), &before) {
        if !plan.targets.is_empty() && *before == fingerprint(&plan.targets) {
            error = Some(verify::unchanged(&plan.targets));
        }
    }
    // The previous attempt's saved check output has served this attempt's
    // agent: gone before the check runs, so a check that scans the folder
    // (`grep -r`, a spell checker) never finds its own earlier output.
    verify::forget_log(plan, t.unit);
    let mut check = if steps_ok && error.is_none() {
        run_checks(&ctx.checks, |cmd| run_check(cmd, plan, &env, ctx.timeout))
    } else {
        None
    };
    // A failed check's whole output, when longer than the retry is shown,
    // is saved where the retry's agent can search it; a passed unit's goes.
    if let Some(c) = check.as_mut() {
        if let Some(full) = c.full.take().filter(|_| !c.ok) {
            c.log = verify::save_log(plan, t.unit, &full);
        }
    }
    // Show why a check failed right away, not only in the JSON report.
    if let Some(c) = check.as_ref().filter(|c| !c.ok && !ctx.quiet) {
        let _guard = ctx.print_lock.lock().unwrap_or_else(|e| e.into_inner());
        eprintln!(
            "{} check `{}` failed{}",
            term::red("✗"),
            c.command,
            c.exit_code
                .map_or(String::new(), |x| format!(" (exit {x})"))
        );
        for line in c
            .output
            .lines()
            .rev()
            .take(15)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            eprintln!("  {}", term::muted(line));
        }
        if let (Some(size), Some(log)) = (&c.size, &c.log) {
            eprintln!(
                "  {}",
                term::muted(&format!("whole output ({}): {log}", size.text()))
            );
        }
    }
    Attempt {
        brand: brand.id().to_string(),
        attempt,
        ok: steps_ok && error.is_none() && check.as_ref().is_none_or(|c| c.ok),
        duration_ms: ms(started.elapsed()),
        error,
        steps,
        check,
        rechecked: false,
        read_only_changed: read_only_changed.unwrap_or_default(),
    }
}
