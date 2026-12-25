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

mod dry_run;
mod env;
mod step;
mod unit;

pub use dry_run::*;
pub use env::*;
use step::*;
pub use unit::*;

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
pub(crate) use live::{notes_explained, HOOKS_EXPLAINED as LIVE_NOTES_EXPLAINED};
use process::{Output, ProcessResult};
pub use recheck::{never_worked, recheck_unit, FailedOn, Recheck};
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
    /// targets (`auto resume`: the units an earlier run didn't finish; a
    /// new run whose units were worked out before it was recorded, which
    /// then tells its observer itself).
    pub units: Option<Planned>,
    /// A check of the agent's final reply, inside every attempt (so a
    /// failure is retried, with the reason, like a failing `check`). A
    /// chain link that hands on KAT findings uses it for its packet.
    pub reply_gate: Option<ReplyGate>,
    /// Warnings the caller has already shown: not said again (each
    /// warning is said once per run).
    pub warned: Vec<String>,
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

impl Planned {
    /// A new run's units, from [`split_units`]: each one's targets, in order.
    pub fn of(list: Vec<Vec<String>>) -> Planned {
        Planned {
            total: list.len(),
            units: list
                .into_iter()
                .enumerate()
                .map(|(index, paths)| UnitSpec {
                    index,
                    paths,
                    ..UnitSpec::default()
                })
                .collect(),
        }
    }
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
    // A new conversation: every agent's tokens (Claude's subagents too).
    let usage = parsed
        .all_agents
        .map_or(parsed.usage, |all| parsed.usage.with_tokens(all));
    Ok((parsed.text, usage))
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
    /// Units run side by side (`--jobs`).
    parallel: bool,
}

/// One attempt of one unit: what [`run_attempt`] needs besides the plan.
struct Try<'a> {
    /// The unit's position (0-based) and label.
    unit: usize,
    label: &'a str,
    attempt: u32,
    /// The plan step to start at (a retry of a multi-step flow starts at
    /// the step that failed; the steps before it are done).
    from: usize,
    /// What went wrong before (a retry, or a resumed unit's last run),
    /// for the step the attempt starts at.
    previous: Option<&'a str>,
    /// Continue this conversation on the step the attempt starts at.
    conversation: Option<brands::session::Session>,
    /// `conversation` is the failed attempt's own (a retry): the step it
    /// starts at is sent only what went wrong, not the whole prompt again.
    retry_in_conversation: bool,
    /// What each conversation the unit ran in has cost in all, as reported:
    /// a step that continues one is charged only for what it added.
    counted: &'a [(String, Usage)],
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
            let mut planned = Planned::of(list);
            if let Some((c, cost)) = conversation {
                for u in &mut planned.units {
                    u.conversation = Some(c.clone());
                    u.conversation_cost = cost;
                }
            }
            planned
        }
    };
    let jobs = x.jobs.max(1).min(units.len().max(1));
    let notes = observer
        .run_ids()
        .and_then(|ids| crate::notes::deliver::Channel::open(&ids, flow));
    let stream = streams(x, units.len());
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
        warned: Mutex::new(x.warned.clone()),
        notes,
        reply_gate: x.reply_gate.clone(),
        parallel: jobs > 1,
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

/// Whether a run of `units` units streams the agent's output to the
/// terminal (and shows its plan, warnings included, in a header) rather
/// than capturing it. A cost cap needs each step's cost, which agents
/// report only in their JSON output, so it is captured; so is output for a
/// report, several units, or a stdout that isn't a terminal (a script, a
/// pipe, an agent calling auto), whose cost, refused tools and errors are
/// read from the agent's structured output.
pub fn streams(x: &ExecOptions, units: usize) -> bool {
    !x.capture
        && x.budget.is_none()
        && units == 1
        && std::io::IsTerminal::is_terminal(&std::io::stdout())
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
    let (list, warnings) = split_units(cat, flow, base, each, batch, check)?;
    for w in &warnings {
        term::warn(w);
    }
    Ok(list)
}

/// [`units`] without printing: the units (never empty) and the warnings
/// resolving the targets gave (`--dry-run` shows the first unit's plan).
pub fn split_units(
    cat: &Catalog,
    flow: &Flow,
    base: &RunOptions,
    each: bool,
    batch: usize,
    check: Option<&str>,
) -> Result<(Vec<Vec<String>>, Vec<String>)> {
    if !each {
        return Ok((vec![base.paths.clone()], Vec::new()));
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
    if targets.is_empty() {
        bail!("--each needs targets: pass --path (globs work) or give the flow default files");
    }
    let names: Vec<String> = targets.iter().map(|t| t.display().to_string()).collect();
    let list = names.chunks(batch.max(1)).map(<[String]>::to_vec).collect();
    Ok((list, warnings))
}

/// Why `flow` can't give each agent several files (`--batch`), if it
/// can't: a prompt, output or check that names one file (`{{path}}`)
/// would work on the first of each group only.
pub fn batch_refusal(cat: &Catalog, flow: &Flow) -> Result<Option<String>> {
    let prompts = crate::catalog::resolve_prompts(cat, flow)?;
    Ok(compose::names_one_target(flow, &prompts).map(|place| {
        format!(
            "--batch gives each agent several files, but {place} of flow '{}' names one file ({{{{path}}}}) — \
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
