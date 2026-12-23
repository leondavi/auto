//! The execution engine: turns a flow plus options into agent runs.
//!
//! - **Units:** the flow runs once over all targets, or once per target
//!   (`--each`), optionally `--jobs N` at a time.
//! - **Resilience:** each unit tries its brand chain (main brand, then
//!   `--fallback` brands); each brand gets `--retries` extra attempts with
//!   exponential back-off; `--timeout` kills hung steps.
//! - **Checks:** a `--check` command must pass after the agent ran, or the
//!   attempt counts as failed.
//! - **Reports:** results are collected into a [`Report`] for the terminal,
//!   `--json`, `--report FILE` and Markdown CI summaries.

pub mod budget;
mod denied;
mod live;
pub mod process;
mod recheck;
pub mod report;
mod verify;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use crate::brands::{self, AgentRequest, Brand};
use crate::catalog::{Catalog, Flow};
use crate::compose::{self, Plan, RunOptions};
use crate::config::Workspace;
use crate::scan;
use crate::term;
use crate::usage::Usage;
use process::{Output, ProcessResult};
pub use recheck::{recheck_unit, FailedOn, Recheck};
pub use report::Report;
use report::{ms, Attempt, StepReport, UnitReport};
pub use verify::attempt_feedback;
pub use verify::FAILED_MARKER;
pub use verify::LOG_DIR;
use verify::{
    declared_failure, fingerprint, guarded_dirs, missing_outputs, read_only_changed, run_check,
    NOT_PRODUCED,
};

/// How to execute; `None` fields fall back to the flow's own settings.
#[derive(Debug, Clone, Default)]
pub struct ExecOptions {
    /// One unit per target instead of one unit for all targets.
    pub each: bool,
    /// With `each`: up to this many targets per unit (`--batch`; 0 or 1:
    /// one each).
    pub batch: usize,
    /// Units run in parallel (0 or 1 = one at a time).
    pub jobs: usize,
    pub retries: Option<u32>,
    pub fallback: Vec<String>,
    pub timeout: Option<Duration>,
    pub check: Option<String>,
    /// Collect agent output (for reports / parallel runs) instead of
    /// streaming it to the terminal.
    pub capture: bool,
    /// Don't print agent output (JSON mode prints only the report).
    pub quiet: bool,
    /// First retry delay (doubles each time, capped at 30 s).
    pub retry_delay: Option<Duration>,
    /// Ignore fallback brands (compare runs each brand on its own).
    pub no_fallback: bool,
    /// Spending cap (`--max-cost`), shared across units and chain links.
    pub budget: Option<std::sync::Arc<budget::Budget>>,
    /// Run exactly these units instead of working them out from the
    /// targets (`auto resume`: the units an earlier run didn't finish).
    pub units: Option<Planned>,
    /// A check of the agent's final reply, inside every attempt (so a
    /// failure is retried, with the reason, like a failing `check`). A
    /// chain link that hands on KAT findings uses it for its packet.
    pub reply_gate: Option<ReplyGate>,
    /// Start a one-unit run's first attempt in this conversation (agent
    /// id, conversation id) and what it had cost so far: a chain link that
    /// continues the previous link's conversation.
    pub conversation: Option<((String, String), Option<f64>)>,
}

/// A function that judges a final reply: `Err(why)` fails the attempt.
pub type ReplyJudge = dyn Fn(&str) -> Result<(), String> + Send + Sync;

/// Judges an attempt's final reply (see [`ReplyJudge`]).
#[derive(Clone)]
pub struct ReplyGate(pub std::sync::Arc<ReplyJudge>);

impl std::fmt::Debug for ReplyGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReplyGate")
    }
}

/// The units to run, out of how many the whole run has.
#[derive(Debug, Clone, Default)]
pub struct Planned {
    pub units: Vec<UnitSpec>,
    pub total: usize,
}

/// One unit of work and what an earlier run learned about it.
#[derive(Debug, Clone, Default)]
pub struct UnitSpec {
    /// Its position in the run (0-based; for a resume, the original run's).
    pub index: usize,
    /// Targets as given: patterns, or one file with `--each`.
    pub paths: Vec<String>,
    /// Why the earlier run's attempt failed, for the first attempt's prompt
    /// (later attempts are told about their own predecessor, as usual).
    pub previous: Option<String>,
    /// Continue this agent conversation (agent id, conversation id) on the
    /// first attempt with that agent, instead of starting a new one.
    pub conversation: Option<(String, String)>,
    /// What that conversation had cost in all when it was recorded (the
    /// earlier run counted it already).
    pub conversation_cost: Option<f64>,
}

/// Ask an agent one read-only question and return its final message and
/// usage. Used for drafting flows (`auto create`) and judging comparisons.
pub fn ask(
    ws: &Workspace,
    brand_id: &str,
    prompt: &str,
    workdir: &std::path::Path,
    timeout: Duration,
) -> Result<(String, Usage)> {
    let brand = brands::find(&ws.config, brand_id)
        .with_context(|| format!("unknown brand '{brand_id}'"))?;
    let settings = ws.config.brand(brand.id());
    let program = brands::binary_for(brand.as_ref(), &settings);
    let executable = scan::locate(&program)
        .with_context(|| format!("'{program}' is not installed (try `auto --scan`)"))?;
    let req = AgentRequest {
        prompt: prompt.to_string(),
        model: settings.model.clone(),
        autonomy: crate::config::Autonomy::Plan,
        extra_args: settings.extra_args.clone(),
        structured: brand.supports_structured(),
        // A question needs reading at most: no edits, commands, skills or
        // MCP servers (each would cost context on every turn).
        tools: Some(vec![crate::catalog::Tool::Read]),
        ..AgentRequest::default()
    };
    let inv = brand.invocation(&req, &settings);
    let r = process::run(
        &executable,
        &inv,
        workdir,
        &[child_depth()],
        Output::Capture,
        Some(timeout),
    )?;
    if !r.success {
        let why = if r.timed_out {
            "timed out".to_string()
        } else {
            process::tail(&format!("{}{}", r.stderr, r.stdout), 400)
        };
        bail!("{} failed: {why}", brand.display_name());
    }
    let parsed = brand.parse_output(&r.stdout);
    Ok((parsed.text, parsed.usage))
}

/// Progress events while a flow runs (used to record run history). Every
/// method has a no-op default. `index` is 0-based, in unit order.
pub trait Observer: Sync {
    /// The work was split into these units (each one's targets as given),
    /// so an interrupted run can be resumed with exactly the units it had.
    fn planned(&self, _units: &[Vec<String>]) {}
    fn unit_started(&self, _index: usize, _label: &str) {}
    fn attempt_started(&self, _index: usize, _brand: &str, _attempt: u32) {}
    fn unit_finished(&self, _index: usize, _label: &str, _unit: &UnitReport) {}
    /// Which recorded run this is, so it can take live notes (`auto note`).
    fn run_ids(&self) -> Option<crate::notes::deliver::RunIds> {
        None
    }
}

/// How many auto runs are nested around this process: an agent started by
/// auto gets `AUTO_DEPTH=1`, and so on.
pub fn depth() -> u32 {
    std::env::var("AUTO_DEPTH")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Agents can call auto, which starts agents, which call auto… Stop that at
/// `AUTO_MAX_DEPTH` (default 3) before it runs away with time and money.
pub fn check_depth() -> Result<()> {
    let max: u32 = std::env::var("AUTO_MAX_DEPTH")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3);
    let d = depth();
    if d >= max {
        bail!(
            "auto is already {d} levels deep (auto started an agent that started auto…); refusing to go deeper. \
             Set AUTO_MAX_DEPTH to allow more."
        );
    }
    Ok(())
}

/// The `AUTO_DEPTH` value for agents this process starts.
fn child_depth() -> (String, String) {
    ("AUTO_DEPTH".to_string(), (depth() + 1).to_string())
}

/// An observer that ignores everything.
pub struct NoObserver;
impl Observer for NoObserver {}

/// Everything a unit needs, shared by the worker threads.
struct Ctx<'a> {
    ws: &'a Workspace,
    cat: &'a Catalog,
    flow: &'a Flow,
    base: &'a RunOptions,
    chain: Vec<String>,
    retries: u32,
    timeout: Option<Duration>,
    /// The flow's own check, then `--check` (a chain's final gate): both must pass.
    checks: Vec<String>,
    output: Output,
    quiet: bool,
    retry_delay: Duration,
    print_lock: Mutex<()>,
    observer: &'a dyn Observer,
    budget: Option<std::sync::Arc<budget::Budget>>,
    /// Warnings already printed (each once per run, not once per unit).
    warned: Mutex<Vec<String>>,
    /// Live notes (`auto note`) for this run, when it takes them.
    notes: Option<crate::notes::deliver::Channel>,
    reply_gate: Option<ReplyGate>,
}

/// One attempt of one unit: what [`run_attempt`] needs besides the plan.
struct Try<'a> {
    /// The unit's position (0-based) and label.
    unit: usize,
    label: &'a str,
    attempt: u32,
    /// What went wrong before (a retry, or a resumed unit's last run).
    previous: Option<&'a str>,
    /// Continue this conversation on the first step.
    conversation: Option<brands::session::Session>,
    /// `conversation` is the failed attempt's own (a retry): the first step
    /// is sent only what went wrong, not the whole prompt again.
    retry_in_conversation: bool,
    /// What each conversation the unit ran in has cost in all, as reported:
    /// a step that continues one is charged only for what it added.
    counted: &'a [(String, f64)],
    /// The agent gets notes between tool calls (Claude Code's hooks).
    hooks: bool,
    /// When the unit's first attempt started, and (for `must_edit`) its
    /// targets then. A retry is told the files may already hold an earlier
    /// attempt's changes, so outputs and edits count from the unit's start,
    /// not from the retry's: a retry that finds the edit already right and
    /// only fixes what the check complained about has not "changed nothing".
    unit_started: std::time::SystemTime,
    baseline: Option<&'a [(PathBuf, u64)]>,
    /// Read-only folders the agent's CLI can't keep read-only, as they
    /// were when the unit started: checked after the steps.
    seals: &'a [&'a crate::tree::Seal],
}

/// Run `flow` and return the report (never fails just because an agent
/// failed — that is recorded in the report).
#[cfg(all(test, unix))]
pub fn run(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    base: &RunOptions,
    x: &ExecOptions,
) -> Result<Report> {
    run_observed(ws, cat, flow, base, x, &NoObserver)
}

/// [`run`], reporting progress to `observer` as units start and finish.
pub fn run_observed(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    base: &RunOptions,
    x: &ExecOptions,
    observer: &dyn Observer,
) -> Result<Report> {
    let started = Instant::now();
    // Every unit's plan names the same large files, looked for once.
    let _large = compose::LargeFilesOnce::begin();
    let Planned { units, total } = match &x.units {
        Some(p) => p.clone(),
        None => {
            let list = units(cat, flow, base, x.each, x.batch, x.check.as_deref())?;
            observer.planned(&list);
            let conversation = x.conversation.clone().filter(|_| list.len() == 1);
            Planned {
                total: list.len(),
                units: list
                    .into_iter()
                    .enumerate()
                    .map(|(index, paths)| UnitSpec {
                        index,
                        paths,
                        conversation: conversation.as_ref().map(|(c, _)| c.clone()),
                        conversation_cost: conversation.as_ref().and_then(|(_, cost)| *cost),
                        ..UnitSpec::default()
                    })
                    .collect(),
            }
        }
    };
    let jobs = x.jobs.max(1).min(units.len().max(1));
    let notes = observer
        .run_ids()
        .and_then(|ids| crate::notes::deliver::Channel::open(&ids, flow));
    // A cost cap needs each step's cost, which agents report only in their
    // JSON output: capture it (output is shown when each step finishes).
    let stream = !x.capture && x.budget.is_none() && jobs == 1 && units.len() == 1;
    let ctx = Ctx {
        ws,
        cat,
        flow,
        base,
        chain: if x.no_fallback {
            brand_chain(
                ws,
                &Flow {
                    fallback: vec![],
                    ..flow.clone()
                },
                base,
                &[],
            )?
        } else {
            brand_chain(ws, flow, base, &x.fallback)?
        },
        retries: x.retries.or(flow.retries).unwrap_or(0),
        timeout: x.timeout.or(flow.timeout.map(Duration::from_secs)),
        checks: checks_of(flow.check.as_deref(), x.check.as_deref()),
        output: if stream { Output::Tee } else { Output::Capture },
        quiet: x.quiet,
        retry_delay: x.retry_delay.unwrap_or(Duration::from_secs(1)),
        print_lock: Mutex::new(()),
        observer,
        budget: x.budget.clone(),
        warned: Mutex::new(Vec::new()),
        notes,
        reply_gate: x.reply_gate.clone(),
    };

    let results: Vec<Mutex<Option<UnitReport>>> = units.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(spec) = units.get(i) else { break };
                let label = unit_label(flow, &spec.paths);
                observer.unit_started(spec.index, &label);
                let report = run_unit(&ctx, spec, total);
                if let Some(n) = &ctx.notes {
                    n.unit_finished(spec.index);
                }
                observer.unit_finished(spec.index, &label, &report);
                *results[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(report);
            });
        }
    });
    let reports = results
        .into_iter()
        .filter_map(|m| m.into_inner().unwrap_or_else(|e| e.into_inner()))
        .collect();
    Ok(Report::new(&flow.name, reports, started.elapsed()))
}

/// Split the work: one unit with the given paths, or one per target.
fn units(
    cat: &Catalog,
    flow: &Flow,
    base: &RunOptions,
    each: bool,
    batch: usize,
    check: Option<&str>,
) -> Result<Vec<Vec<String>>> {
    if !each {
        return Ok(vec![base.paths.clone()]);
    }
    if batch > 1 {
        if let Some(why) = batch_refusal(cat, flow)? {
            bail!("{why}");
        }
        if check.is_some_and(compose::needs_one_target) {
            bail!(
                "--batch gives each agent several files, but --check names one file ({{{{path}}}}) — \
                 use {{{{files}}}} there, or run with --each alone"
            );
        }
    }
    let cwd = std::env::current_dir().context("reading current directory")?;
    let patterns = if base.paths.is_empty() {
        &flow.files
    } else {
        &base.paths
    };
    let mut warnings = Vec::new();
    let targets = compose::resolve_targets(&cwd, patterns, &mut warnings)?;
    for w in &warnings {
        term::warn(w);
    }
    if targets.is_empty() {
        bail!("--each needs targets: pass --path (globs work) or give the flow default files");
    }
    let names: Vec<String> = targets.iter().map(|t| t.display().to_string()).collect();
    Ok(names.chunks(batch.max(1)).map(<[String]>::to_vec).collect())
}

/// Why `flow` can't give each agent several files (`--batch`), if it
/// can't: a prompt, output or check that names one file (`{{path}}`)
/// would work on the first of each group only.
pub fn batch_refusal(cat: &Catalog, flow: &Flow) -> Result<Option<String>> {
    let prompts = crate::catalog::resolve_prompts(cat, flow)?;
    Ok(compose::names_one_target(flow, &prompts).map(|place| {
        format!(
            "--batch gives each agent several files, but {place} of {} names one file ({{{{path}}}}) — \
             use {{{{files}}}} there, or run with --each alone",
            flow.name
        )
    }))
}

/// Fail when an agent the run would use (its brand, the flow's or the
/// configured default, and the fallbacks) is unknown: [`run_observed`]
/// would refuse it, so callers can say so before recording anything.
pub fn check_brands(
    ws: &Workspace,
    flow: &Flow,
    base: &RunOptions,
    fallback: &[String],
) -> Result<()> {
    brand_chain(ws, flow, base, fallback).map(|_| ())
}

/// Main brand followed by fallbacks, canonical ids, no duplicates.
fn brand_chain(
    ws: &Workspace,
    flow: &Flow,
    base: &RunOptions,
    fallback: &[String],
) -> Result<Vec<String>> {
    let main = base
        .brand
        .clone()
        .or_else(|| flow.brand.clone())
        .unwrap_or_else(|| ws.config.default_brand.clone());
    let fallback = if fallback.is_empty() {
        &flow.fallback
    } else {
        fallback
    };
    let mut chain: Vec<String> = Vec::new();
    for id in std::iter::once(&main).chain(fallback) {
        let Some(brand) = brands::find(&ws.config, id) else {
            bail!(
                "unknown brand '{id}' (known: {})",
                brands::ids(&ws.config).join(", ")
            );
        };
        if !chain.iter().any(|c| c == brand.id()) {
            chain.push(brand.id().to_string());
        }
    }
    Ok(chain)
}

/// Run one unit through the brand chain with retries.
fn run_unit(ctx: &Ctx, spec: &UnitSpec, total: usize) -> UnitReport {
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
    let mut counted: Vec<(String, f64)> = spec
        .conversation
        .as_ref()
        .zip(spec.conversation_cost)
        .map(|((_, id), cost)| (id.clone(), cost))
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
                // Only for one-step flows: the retry's first step goes back
                // into that conversation, and with several steps the
                // conversation is the last step's, not the first's.
                .map(|c| (c, false))
                .or_else(|| {
                    (plan.steps.len() == 1)
                        .then(|| retry_session(attempts.last(), brand.as_ref(), plan.retry_fresh))
                        .flatten()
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
            // An agent whose CLI can't be started at all, or refuses to
            // start in this folder, fails the same way on every retry: on to
            // the fallback agent, if there is one.
            let cant_start = result.steps.iter().any(cant_start);
            counted.extend(conversation_costs(&result.steps));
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

/// The conversation a retry goes back into: the failed attempt's own, with
/// the same agent, so the retry keeps what it already read and tried (and,
/// for Claude Code, its cached context) instead of starting again. Claude
/// Code resumes into a copy (`--fork-session`); Gemini CLI, Copilot CLI and
/// Codex continue the conversation itself. Not for a custom agent (auto
/// can't resume it), a fallback agent (another CLI), an attempt whose agent
/// didn't finish its turn, or a flow with `"retry": "fresh"` — except
/// when only the findings block (KAT) was missing or refused: the work is
/// done, so that retry always goes back in.
fn retry_session(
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
/// Claude Code reports a resumed conversation's cost including the one it
/// continued, which auto already counted. (Its token counts are the step's
/// own.) Remembers the conversation's new total for the steps after it.
fn charge_own_share(
    report: &mut StepReport,
    session: &brands::session::Session,
    counted: &mut Vec<(String, f64)>,
) {
    let continued = match session {
        brands::session::Session::Resume { id, .. } => Some(id.as_str()),
        _ => None,
    };
    let before =
        continued.and_then(|id| counted.iter().rev().find(|(s, _)| s == id).map(|(_, c)| *c));
    if let (Some(total), Some(before)) = (report.usage.cost_usd, before) {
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
        report.session_cost_usd = before;
    }
    counted.extend(conversation_costs(std::slice::from_ref(report)));
}

/// Each step's conversation and what it had cost in all, as reported.
fn conversation_costs(steps: &[StepReport]) -> Vec<(String, f64)> {
    steps
        .iter()
        .filter_map(|s| {
            let total = s.session_cost_usd.or(s.usage.cost_usd)?;
            Some((s.session.clone()?, total))
        })
        .collect()
}

/// The prompt of a retry that goes back into the failed attempt's
/// conversation: the agent already has the task, so only what went wrong.
fn retry_prompt(feedback: &str) -> String {
    format!(
        "# The previous attempt failed\n\n{feedback}\n\nYour changes from that attempt may still be in the files. \
         Inspect them and fix what failed rather than starting over, then finish the task as it was asked \
         (including how your reply must end).\n"
    )
}

/// The prompt that continues a step its agent's CLI stopped at the cost cap,
/// while the run still has money left.
const COST_CAP_RAISED: &str = "You were stopped partway because you reached the cost limit set for this step. You may go on: \
     carry on with the task where you left off (check the files first: your last change may be partial).\n";

/// How many times one step goes on after its agent's CLI stopped it at the
/// cost cap, before the run is stopped.
const MAX_COST_CONTINUATIONS: u32 = 3;

/// How a refused findings block (KAT) starts the attempt's error.
pub const FINDINGS_REFUSED: &str = "findings refused (kat):";

/// One try of the whole plan with one brand: every step, then the check.
fn run_attempt(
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
    for (i, step) in plan.steps.iter().enumerate() {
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
        let base_prompt = match t.previous {
            Some(feedback) if t.retry_in_conversation && i == 0 => retry_prompt(feedback),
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
        // A natural pause: notes added so far go with the prompt.
        let mut prompt = base_prompt.clone();
        if let Some(n) = &ctx.notes {
            let how = live::pause_how(t.label, plan, i, &step.label, attempt);
            let texts = n.at_pause(t.unit, &how, true);
            if !texts.is_empty() {
                prompt.push_str(&crate::notes::prompt_block(&texts));
            }
        }
        // auto chooses the conversation's id where the CLI lets it (a new
        // one, or a fork's copy), so the run can always print how to get back in.
        let wanted = match (&t.conversation, i) {
            (Some(c), 0) => c.clone(),
            _ => step.request.session.clone(),
        };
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
                // A retry in the same conversation was told this already.
                if !(t.retry_in_conversation && i == 0) {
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
    if read_only_error.is_some() {
        error = read_only_error;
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

/// The checks a run owes: the flow's own `check`, then `--check` (in a
/// chain, the chain's final gate on its last link). `--check` adds a gate;
/// it never switches off the flow's own (the same command runs once).
pub fn checks_of(flow: Option<&str>, extra: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = flow.into_iter().map(String::from).collect();
    if let Some(e) = extra.filter(|e| !out.iter().any(|c| c == e)) {
        out.push(e.to_string());
    }
    out
}

/// Run `checks` in order, stopping at the first failure. The report is the
/// failing check's, else the last one's (`None`: no checks).
pub fn run_checks(
    checks: &[String],
    mut run: impl FnMut(&str) -> report::CheckReport,
) -> Option<report::CheckReport> {
    let mut last = None;
    for cmd in checks {
        let c = run(cmd);
        let failed = !c.ok;
        last = Some(c);
        if failed {
            break;
        }
    }
    last
}

/// The agent of an attempt, and where and how it runs.
struct Agent<'a> {
    brand: &'a dyn Brand,
    executable: &'a std::path::Path,
    env: &'a [(String, String)],
    /// Variables removed from the agent's environment.
    unset: &'static [&'static str],
    workdir: &'a std::path::Path,
}

/// The conversation a step runs in: as wanted, with the id auto chooses
/// where the CLI lets it (custom agents have no conversations to manage).
fn pick_session(brand: &dyn Brand, wanted: &brands::session::Session) -> brands::session::Session {
    if brand.is_custom() {
        wanted.clone()
    } else {
        brands::session::choose_id(brand.id(), wanted)
    }
}

/// The cost cap's word before a paid step.
fn admit(ctx: &Ctx) -> std::result::Result<(), String> {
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
fn count_cost(b: &budget::Budget, brand: &dyn Brand, report: &StepReport, given: Option<f64>) {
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
const NOT_STARTED: &str = "could not start the agent:";

/// The step's agent can't run here: its CLI couldn't be started, or it
/// refused to start in this folder ([`brands::CANT_START`]). A setup
/// problem every retry would hit, not the task.
fn cant_start(s: &StepReport) -> bool {
    not_started(s)
        || s.error
            .as_deref()
            .is_some_and(|e| e.starts_with(brands::CANT_START))
}

/// The step never ran: its agent's CLI couldn't be started.
fn not_started(s: &StepReport) -> bool {
    s.exit_code.is_none()
        && !s.timed_out
        && s.error
            .as_deref()
            .is_some_and(|e| e.starts_with(NOT_STARTED))
}

/// What is left of the run's cost cap, for an agent CLI that can stop
/// itself there (Claude Code's `--max-budget-usd`).
fn in_step_cap(ctx: &Ctx, brand: &dyn Brand) -> Option<f64> {
    ctx.budget
        .as_ref()
        .filter(|_| brand.caps_cost_in_step())
        .map(|b| b.remaining())
}

/// Run one agent step and report it: its output, usage, conversation and
/// the model it was asked to use. A hard note can stop it
/// (`stopped_for_note`).
fn run_step(ctx: &Ctx, a: &Agent, req: &AgentRequest, label: &str, unit: usize) -> StepReport {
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
fn continue_after_stop(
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
fn warn_once(ctx: &Ctx, w: String) {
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

fn step_report(brand: &dyn Brand, label: &str, r: ProcessResult) -> StepReport {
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

/// Run a chain link's handover check: like `--check`, with the handed-over
/// files as the targets (`AUTO_TARGETS`) and the plan's placeholders.
pub fn handover_check(
    cmd: &str,
    plan: &Plan,
    files: &[std::path::PathBuf],
    timeout: Option<Duration>,
) -> report::CheckReport {
    let mut plan = plan.clone();
    plan.targets = files.to_vec();
    // `{{path}}` means the handed-over files too, not the link's input.
    let first = files
        .first()
        .map(|f| f.display().to_string())
        .unwrap_or_default();
    plan.vars.insert("path".into(), first);
    let scratch = Scratch::new().ok();
    verify::run_check(cmd, &plan, &env_for(&plan, scratch.as_ref()), timeout)
}

/// Run a flow's own `check` exactly as its agent's run would (on the
/// run's own targets), e.g. when a chain link is re-checked by hand.
pub fn flow_check(cmd: &str, plan: &Plan, timeout: Option<u64>) -> report::CheckReport {
    let scratch = Scratch::new().ok();
    verify::run_check(
        cmd,
        plan,
        &env_for(plan, scratch.as_ref()),
        timeout.map(Duration::from_secs),
    )
}

/// Agents run `auto …` themselves (e.g. `auto handover check`), and must
/// get this auto, not another one on the PATH (an older install, or an
/// unrelated tool of the same name). With `shim`, a folder holding only a
/// link to this auto (see [`auto_shim`]), that folder goes first on the
/// PATH: it can shadow nothing else, unlike putting auto's own folder
/// (`/opt/homebrew/bin`, say) before the user's `python` or `node` shims.
/// Without one, this auto's folder is appended when no `auto` is on the
/// PATH. `None`: leave PATH alone.
pub fn path_with_auto() -> Option<String> {
    path_for_agents(None)
}

fn path_for_agents(shim: Option<&std::path::Path>) -> Option<String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<std::path::PathBuf> = std::env::split_paths(&path).collect();
    match shim {
        Some(dir) => dirs.insert(0, dir.to_path_buf()),
        None => {
            if which::which("auto").is_ok() {
                return None;
            }
            dirs.push(std::env::current_exe().ok()?.parent()?.to_path_buf());
        }
    }
    std::env::join_paths(dirs)
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

/// A `bin` folder in `scratch` holding only `auto`, a link to this auto
/// (a symbolic link; a hard link on Windows, which needs no privilege).
/// `None` when it can't be made.
fn auto_shim(scratch: &Scratch) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = scratch.0.join("bin");
    std::fs::create_dir(&dir).ok()?;
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&exe, dir.join("auto"));
    #[cfg(windows)]
    let made = std::fs::hard_link(&exe, dir.join("auto.exe"));
    #[cfg(not(any(unix, windows)))]
    let made: std::io::Result<()> = Err(std::io::ErrorKind::Unsupported.into());
    made.ok().map(|()| dir)
}

/// Variables a parent agent (auto run from inside Claude Code) passes down
/// that would make a different agent look like that parent: removed from
/// that agent's environment.
fn identity_env(brand: &str) -> &'static [&'static str] {
    if brand == "claude" {
        return &[];
    }
    &[
        "CLAUDE_CODE_SESSION_ID",
        "CLAUDE_PID",
        "CLAUDECODE",
        "AI_AGENT",
    ]
}

/// The longest `AUTO_TARGETS` value (bytes); see [`env_for`].
const TARGETS_ENV_MAX: usize = 64 * 1024;

/// Environment for agents and checks: the flow, its targets, the auto
/// home, the PATH (see [`path_with_auto`]) and every flow variable as
/// `AUTO_VAR_<NAME>` (upper-cased, other characters → `_`). `scratch`,
/// the attempt's private folder, holds the full target list when it is
/// too long for one variable, and the link to this auto.
pub(crate) fn env_for(plan: &Plan, scratch: Option<&Scratch>) -> Vec<(String, String)> {
    let targets: Vec<String> = plan
        .targets
        .iter()
        .map(|t| t.display().to_string())
        .collect();
    let all = targets.join("\n");
    // One environment string is capped (128 KiB on Linux): past that the
    // agent couldn't even start. The whole list goes in a file named by
    // AUTO_TARGETS_FILE (in the private scratch folder, never a guessable
    // path in a shared temp folder), and AUTO_TARGETS keeps the targets
    // that fit.
    let mut file_env = None;
    let listed = if all.len() > TARGETS_ENV_MAX {
        if let Some(file) = scratch.and_then(|s| s.write("targets.txt", &all).ok()) {
            file_env = Some(("AUTO_TARGETS_FILE".to_string(), file.display().to_string()));
        }
        let mut cut = 0;
        for t in &targets {
            if cut + t.len() + 1 > TARGETS_ENV_MAX {
                break;
            }
            cut += t.len() + 1;
        }
        all[..cut.saturating_sub(1)].to_string()
    } else {
        all
    };
    let mut env = vec![
        ("AUTO_FLOW".to_string(), plan.flow.clone()),
        ("AUTO_TARGETS".to_string(), listed),
        ("AUTO_HOME".to_string(), plan.home.display().to_string()),
        child_depth(),
    ];
    env.extend(file_env);
    let shim = scratch.and_then(auto_shim);
    if let Some(path) = path_for_agents(shim.as_deref()) {
        env.push(("PATH".to_string(), path));
    }
    for (name, value) in &plan.user_vars {
        let key: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .collect();
        env.push((format!("AUTO_VAR_{key}"), value.clone()));
    }
    env
}

pub(crate) fn failed_attempt(brand: &str, attempt: u32, error: String) -> Attempt {
    Attempt {
        brand: brand.to_string(),
        attempt,
        ok: false,
        duration_ms: 0,
        error: Some(error),
        steps: vec![],
        check: None,
        rechecked: false,
        read_only_changed: Vec::new(),
    }
}

fn finish(
    ctx: &Ctx,
    targets: Vec<String>,
    brand: Option<String>,
    attempts: Vec<Attempt>,
    started: Instant,
    label: &str,
) -> UnitReport {
    let usage = attempts
        .iter()
        .flat_map(|a| a.steps.iter())
        .fold(Usage::default(), |acc, s| acc.add(s.usage));
    let mut unit = UnitReport {
        targets,
        ok: attempts.last().is_some_and(|a| a.ok),
        brand,
        duration_ms: ms(started.elapsed()),
        usage,
        reason: None,
        attempts,
        reused: false,
    };
    // Keep the reason with the unit: the run record, the JSON report and the
    // dashboard all read it from here.
    unit.reason = (!unit.ok).then(|| unit.failure());
    // Captured output is printed whole, one unit at a time.
    if ctx.output == Output::Capture && !ctx.quiet {
        let _guard = ctx.print_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mark = if unit.ok {
            term::green("✓")
        } else {
            term::red("✗")
        };
        println!(
            "\n{mark} {} {}",
            term::accent(label),
            term::muted(&format!("· {}", unit.brand.as_deref().unwrap_or("—")))
        );
        match unit.output() {
            Some(text) if !text.trim().is_empty() => println!("{}", text.trim_end()),
            _ if !unit.ok => println!("{}", term::muted(&unit.failure())),
            _ => {}
        }
    }
    unit
}

fn progress(ctx: &Ctx, index: usize, total: usize, label: &str, brand: &str, attempt: u32) {
    if ctx.quiet && total == 1 && attempt == 1 {
        return;
    }
    let _guard = ctx.print_lock.lock().unwrap_or_else(|e| e.into_inner());
    let retry = if attempt > 1 {
        format!(" (retry {})", attempt - 1)
    } else {
        String::new()
    };
    eprintln!(
        "{} {} {} {}{}",
        term::accent("◆"),
        term::muted(&format!("[{index}/{total}]")),
        label,
        term::muted(&format!("via {brand}")),
        term::muted(&retry)
    );
}

/// Display label of a unit: its target (+N more), or the flow name.
fn unit_label(flow: &Flow, paths: &[String]) -> String {
    if paths.is_empty() {
        flow.name.clone()
    } else {
        short(paths)
    }
}

fn short(paths: &[String]) -> String {
    let first = std::path::Path::new(&paths[0])
        .file_name()
        .map_or(paths[0].clone(), |n| n.to_string_lossy().into_owned());
    if paths.len() > 1 {
        format!("{first} +{}", paths.len() - 1)
    } else {
        first
    }
}

/// `--dry-run`: what each fallback agent can't do of what the run asks
/// (a real run plans a fallback only when it gets to it), each warning
/// prefixed with the agent's id.
pub fn fallback_gaps(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    base: &RunOptions,
    fallback: &[String],
) -> Vec<String> {
    let Ok(chain) = brand_chain(ws, flow, base, fallback) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for id in chain.iter().skip(1) {
        let opts = RunOptions {
            brand: Some(id.clone()),
            ..base.clone()
        };
        if let Ok(plan) = compose::plan(ws, cat, flow, &opts) {
            for w in unenforced_warning(&plan).into_iter().chain(plan.gaps) {
                out.push(format!("if it falls back to {id}: {w}"));
            }
        }
    }
    out
}

/// Print what would run without running it.
pub fn dry_run(ws: &Workspace, plan: &Plan) -> Result<()> {
    let commands = command_lines(ws, plan)?;
    let brand = brands::find(&ws.config, &plan.brand)
        .with_context(|| format!("unknown brand '{}'", plan.brand))?;
    term::plan_header(plan);
    if let Some(line) = folders_line(plan) {
        term::dim(&line);
    }
    for (i, step) in plan.steps.iter().enumerate() {
        term::step_banner(i + 1, plan.steps.len(), &step.label);
        term::dim(&format!("$ {}", commands[i]));
        if let Some(system) = &step.request.system {
            term::section("system / skills", system);
        }
        let req = live::dry_run_request(brand.as_ref(), plan, &step.request);
        term::section("prompt", &req.prompt);
    }
    Ok(())
}

/// `--dry-run --json`: the plan as data, so another launcher (an agent
/// handing a step to its own subagent, a CI script) can use exactly what
/// auto would send. `prompt` is the step's prompt as composed (everything
/// the flow, its skills, variables, targets and any KAT findings add);
/// `command` is how auto itself would start the agent; `checks` are the
/// commands that must pass afterwards, placeholders filled in.
pub fn dry_run_json(ws: &Workspace, plan: &Plan, checks: &[String]) -> Result<serde_json::Value> {
    let brand = brands::find(&ws.config, &plan.brand)
        .with_context(|| format!("unknown brand '{}'", plan.brand))?;
    let settings = ws.config.brand(brand.id());
    let steps: Vec<serde_json::Value> = plan
        .steps
        .iter()
        .map(|s| {
            let req = live::dry_run_request(brand.as_ref(), plan, &s.request);
            let inv = brand.invocation(&req, &settings);
            serde_json::json!({
                "label": s.label,
                "model": s.request.model,
                "prompt": s.request.prompt,
                "system": s.request.system,
                "command": {
                    "program": inv.program,
                    "args": inv.args,
                    "env": inv.env.iter().cloned().collect::<std::collections::BTreeMap<_, _>>(),
                    "prompt_on_stdin": inv.stdin.is_some(),
                },
            })
        })
        .collect();
    Ok(serde_json::json!({
        "kind": "dry_run",
        "flow": plan.flow,
        "brand": plan.brand,
        "workdir": plan.workdir,
        "targets": plan.targets,
        "outputs": plan.outputs,
        "must_edit": plan.must_edit,
        "checks": checks.iter().map(|c| verify::render_shell(c, plan)).collect::<Vec<_>>(),
        "warnings": plan.warnings,
        "steps": steps,
    }))
}

/// The agent command line of each step (long arguments shortened).
pub fn command_lines(ws: &Workspace, plan: &Plan) -> Result<Vec<String>> {
    let brand = brands::find(&ws.config, &plan.brand)
        .with_context(|| format!("unknown brand '{}'", plan.brand))?;
    let settings = ws.config.brand(brand.id());
    Ok(plan
        .steps
        .iter()
        .map(|s| {
            let req = live::dry_run_request(brand.as_ref(), plan, &s.request);
            brand.invocation(&req, &settings).display(48)
        })
        .collect())
}

/// "folders: …": what the agent may use besides its work folder, in full,
/// and which folders it may only read (and whether its CLI enforces that).
pub fn folders_line(plan: &Plan) -> Option<String> {
    let req = &plan.steps.first()?.request;
    let mut parts = Vec::new();
    if !req.add_dirs.is_empty() {
        let list: Vec<String> = req
            .add_dirs
            .iter()
            .map(|d| d.display().to_string())
            .collect();
        parts.push(format!(
            "folders besides {}: {}",
            plan.workdir.display(),
            list.join(", ")
        ));
    }
    if !req.read_only_dirs.is_empty() {
        let list: Vec<String> = req
            .read_only_dirs
            .iter()
            .map(|d| {
                let how = if plan.skill_dirs.contains(d) {
                    "a skill's folder; the agent is told not to change it".to_string()
                } else if plan.unenforced.contains(d) {
                    format!(
                        "not enforced by {}; auto checks it after the step",
                        plan.brand
                    )
                } else if plan.commands_unchecked {
                    "file edits blocked; allowed commands aren't, so auto checks it after the step"
                        .to_string()
                } else {
                    "enforced".to_string()
                };
                format!("{} ({how})", d.display())
            })
            .collect();
        parts.push(format!("read-only: {}", list.join(", ")));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The warning for read-only folders the plan's agent can't fully keep
/// read-only (its CLI can't, or the flow's allowed commands could change
/// them), if there are any.
pub fn unenforced_warning(plan: &Plan) -> Option<String> {
    let req = &plan.steps.first()?.request;
    let mut parts = Vec::new();
    if !plan.unenforced.is_empty() {
        let list: Vec<String> = plan
            .unenforced
            .iter()
            .map(|d| d.display().to_string())
            .collect();
        parts.push(format!(
            "{} can't keep {} read-only — auto checks it after each step and fails the step if it changed",
            plan.brand,
            list.join(", ")
        ));
    }
    if plan.commands_unchecked {
        parts.push(compose::commands_reach_read_only(&req.allow_commands));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// A per-attempt scratch folder for files handed to the agent; removed on
/// drop. Unique per attempt so parallel units never collide.
pub(crate) struct Scratch(PathBuf);

static SCRATCH_SEQ: AtomicUsize = AtomicUsize::new(0);

/// A new folder in the temp folder that only this user can open (never
/// one that already exists: the temp folder may be shared, `/tmp` on
/// Linux, and a folder or symlink someone else made there first could
/// redirect what auto writes). Not removed by itself.
pub(crate) fn private_temp_dir(prefix: &str) -> Result<PathBuf> {
    let base = std::env::temp_dir();
    for _ in 0..64 {
        let n = SCRATCH_SEQ.fetch_add(1, Ordering::SeqCst);
        let salt = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let dir = base.join(format!("{prefix}-{}-{n}-{salt:x}", std::process::id()));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).with_context(|| format!("creating {}", dir.display())),
        }
    }
    bail!(
        "could not create a private scratch folder in {}",
        base.display()
    )
}

impl Scratch {
    /// A new folder that only this user can open. The temp folder may be
    /// shared (`/tmp` on Linux): a folder or symlink someone else created
    /// there first is never reused, or they could swap the skills file the
    /// agent reads, or point it at one of the user's own files.
    pub(crate) fn new() -> Result<Scratch> {
        private_temp_dir("auto").map(Scratch)
    }

    fn write(&self, name: &str, text: &str) -> Result<PathBuf> {
        let path = self.0.join(name);
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        Ok(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(all(test, unix))]
mod tests;

#[cfg(all(test, unix))]
mod brand_tests;
