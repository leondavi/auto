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

pub mod process;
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
pub use report::Report;
use report::{ms, Attempt, StepReport, UnitReport};
pub use verify::FAILED_MARKER;
use verify::{declared_failure, fingerprint, missing_outputs, run_check};

/// How to execute; `None` fields fall back to the flow's own settings.
#[derive(Debug, Clone, Default)]
pub struct ExecOptions {
    /// One unit per target instead of one unit for all targets.
    pub each: bool,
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
    /// The work was split into `units` units.
    fn planned(&self, _units: usize) {}
    fn unit_started(&self, _index: usize, _label: &str) {}
    fn attempt_started(&self, _index: usize, _brand: &str, _attempt: u32) {}
    fn unit_finished(&self, _index: usize, _label: &str, _unit: &UnitReport) {}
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
    check: Option<String>,
    output: Output,
    quiet: bool,
    retry_delay: Duration,
    print_lock: Mutex<()>,
    observer: &'a dyn Observer,
}

/// Run `flow` and return the report (never fails just because an agent
/// failed — that is recorded in the report).
#[allow(dead_code)] // convenience for callers without an observer (tests)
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
    let units = units(flow, base, x.each)?;
    observer.planned(units.len());
    let jobs = x.jobs.max(1).min(units.len().max(1));
    let stream = !x.capture && jobs == 1 && units.len() == 1;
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
        check: x.check.clone().or_else(|| flow.check.clone()),
        output: if stream { Output::Tee } else { Output::Capture },
        quiet: x.quiet,
        retry_delay: x.retry_delay.unwrap_or(Duration::from_secs(1)),
        print_lock: Mutex::new(()),
        observer,
    };

    let total = units.len();
    let results: Vec<Mutex<Option<UnitReport>>> = units.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(paths) = units.get(i) else { break };
                let label = unit_label(flow, paths);
                observer.unit_started(i, &label);
                let report = run_unit(&ctx, paths.clone(), i + 1, total);
                observer.unit_finished(i, &label, &report);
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
fn units(flow: &Flow, base: &RunOptions, each: bool) -> Result<Vec<Vec<String>>> {
    if !each {
        return Ok(vec![base.paths.clone()]);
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
    Ok(targets
        .into_iter()
        .map(|t| vec![t.display().to_string()])
        .collect())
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
fn run_unit(ctx: &Ctx, paths: Vec<String>, index: usize, total: usize) -> UnitReport {
    let started = Instant::now();
    let mut attempts: Vec<Attempt> = Vec::new();
    let mut targets = Vec::new();
    let label = unit_label(ctx.flow, &paths);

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
        targets = plan
            .targets
            .iter()
            .map(|t| t.display().to_string())
            .collect();

        for attempt in 1..=ctx.retries + 1 {
            ctx.observer.attempt_started(index - 1, brand_id, attempt);
            if total > 1 || attempt > 1 || brand_id != &ctx.chain[0] {
                progress(ctx, index, total, &label, brand_id, attempt);
            } else if ctx.output == Output::Tee {
                term::plan_header(&plan);
            }
            let result = run_attempt(ctx, brand.as_ref(), &executable, &plan, attempt);
            let ok = result.ok;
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
            if attempt <= ctx.retries {
                let delay = ctx.retry_delay * 2u32.saturating_pow(attempt - 1);
                thread::sleep(delay.min(Duration::from_secs(30)));
            }
        }
    }
    let last = attempts.last().map(|a| a.brand.clone());
    finish(ctx, targets, last, attempts, started, &label)
}

/// One try of the whole plan with one brand: every step, then the check.
fn run_attempt(
    ctx: &Ctx,
    brand: &dyn Brand,
    executable: &std::path::Path,
    plan: &Plan,
    attempt: u32,
) -> Attempt {
    let started = Instant::now();
    let started_wall = std::time::SystemTime::now();
    let structured = ctx.output == Output::Capture && brand.supports_structured();
    let settings = ctx.ws.config.brand(brand.id());
    let env = env_for(plan);
    let scratch = match Scratch::new() {
        Ok(s) => s,
        Err(e) => return failed_attempt(brand.id(), attempt, format!("{e:#}")),
    };
    // For flows that edit in place: remember what the targets looked like.
    let before = plan.must_edit.then(|| fingerprint(&plan.targets));
    let mut steps = Vec::new();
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
        let req = AgentRequest {
            system_file,
            structured,
            ..step.request.clone()
        };
        let inv = brand.invocation(&req, &settings);
        let report = match process::run(
            executable,
            &inv,
            &plan.workdir,
            &env,
            ctx.output,
            ctx.timeout,
        ) {
            Ok(r) => step_report(brand, &step.label, r, ctx.output),
            Err(e) => StepReport {
                label: step.label.clone(),
                ok: false,
                exit_code: None,
                timed_out: false,
                duration_ms: 0,
                usage: Usage::default(),
                output: None,
                error: Some(format!("{e:#}")),
            },
        };
        let ok = report.ok;
        steps.push(report);
        if !ok {
            break;
        }
    }
    let steps_ok = steps.iter().all(|s| s.ok);
    // Declared outputs must exist and have been written during this attempt:
    // "ok, but nothing produced" is a failure.
    let missing: Vec<String> = if steps_ok {
        missing_outputs(plan, started_wall)
    } else {
        Vec::new()
    };
    let mut error = (!missing.is_empty())
        .then(|| format!("expected output was not produced: {}", missing.join(", ")));
    // "Ok" with every target untouched is not ok for a flow that edits in place.
    if let (true, Some(before)) = (steps_ok && error.is_none(), &before) {
        if !plan.targets.is_empty() && *before == fingerprint(&plan.targets) {
            error =
                Some("no target file was changed — this flow edits its targets in place".into());
        }
    }
    let check = match (&ctx.check, steps_ok && error.is_none()) {
        (Some(cmd), true) => Some(run_check(cmd, plan, &env, ctx.timeout)),
        _ => None,
    };
    Attempt {
        brand: brand.id().to_string(),
        attempt,
        ok: steps_ok && error.is_none() && check.as_ref().is_none_or(|c| c.ok),
        duration_ms: ms(started.elapsed()),
        error,
        steps,
        check,
    }
}

fn step_report(brand: &dyn Brand, label: &str, r: ProcessResult, output: Output) -> StepReport {
    let parsed = (output != Output::Stream).then(|| brand.parse_output(&r.stdout));
    // The agent can fail a step itself: "AUTO_FAILED: <reason>".
    let declared = parsed.as_ref().and_then(|p| declared_failure(&p.text));
    let error = if let (true, Some(reason)) = (r.success, &declared) {
        Some(format!("agent reported failure: {reason}"))
    } else if r.success {
        None
    } else if r.timed_out {
        Some("timed out".into())
    } else {
        let detail = if r.stderr.trim().is_empty() {
            process::tail(&r.stdout, 300)
        } else {
            process::tail(&r.stderr, 300)
        };
        Some(match r.exit_code {
            Some(code) if detail.is_empty() => format!("exit code {code}"),
            Some(code) => format!("exit code {code}: {detail}"),
            None => "terminated by a signal".into(),
        })
    };
    StepReport {
        label: label.to_string(),
        ok: r.success && declared.is_none(),
        exit_code: r.exit_code,
        timed_out: r.timed_out,
        duration_ms: ms(r.duration),
        usage: parsed.as_ref().map(|p| p.usage).unwrap_or_default(),
        output: parsed.map(|p| p.text),
        error,
    }
}

/// Environment for agents and checks: the flow name and its targets.
/// Environment for agents and checks: the flow, its targets, the auto
/// home, and every flow variable as `AUTO_VAR_<NAME>` (upper-cased, other
/// characters → `_`).
fn env_for(plan: &Plan) -> Vec<(String, String)> {
    let targets: Vec<String> = plan
        .targets
        .iter()
        .map(|t| t.display().to_string())
        .collect();
    let mut env = vec![
        ("AUTO_FLOW".to_string(), plan.flow.clone()),
        ("AUTO_TARGETS".to_string(), targets.join("\n")),
        ("AUTO_HOME".to_string(), plan.home.display().to_string()),
        child_depth(),
    ];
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

fn failed_attempt(brand: &str, attempt: u32, error: String) -> Attempt {
    Attempt {
        brand: brand.to_string(),
        attempt,
        ok: false,
        duration_ms: 0,
        error: Some(error),
        steps: vec![],
        check: None,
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
    let unit = UnitReport {
        targets,
        ok: attempts.last().is_some_and(|a| a.ok),
        brand,
        duration_ms: ms(started.elapsed()),
        usage,
        attempts,
    };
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
            term::gold(label),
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
        term::gold("◆"),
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

/// Print what would run without running it.
pub fn dry_run(ws: &Workspace, plan: &Plan) -> Result<()> {
    let brand = brands::find(&ws.config, &plan.brand)
        .with_context(|| format!("unknown brand '{}'", plan.brand))?;
    let settings = ws.config.brand(brand.id());
    term::plan_header(plan);
    for (i, step) in plan.steps.iter().enumerate() {
        term::step_banner(i + 1, plan.steps.len(), &step.label);
        term::dim(&format!(
            "$ {}",
            brand.invocation(&step.request, &settings).display(48)
        ));
        if let Some(system) = &step.request.system {
            term::section("system / skills", system);
        }
        term::section("prompt", &step.request.prompt);
    }
    Ok(())
}

/// A per-attempt scratch folder for files handed to the agent; removed on
/// drop. Unique per attempt so parallel units never collide.
struct Scratch(PathBuf);

static SCRATCH_SEQ: AtomicUsize = AtomicUsize::new(0);

impl Scratch {
    fn new() -> Result<Scratch> {
        let n = SCRATCH_SEQ.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("auto-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        Ok(Scratch(dir))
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
mod tests {
    use super::*;
    use crate::config::{Config, CustomBrand};
    use std::fs;

    /// A workspace with a custom "agent" that is really a shell script, so
    /// retries, fallback, checks and parallel units can be tested for real.
    fn fixture(name: &str, script: &str) -> (Workspace, PathBuf) {
        let root = std::env::temp_dir().join(format!("auto-exec-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["flows", "prompts", "skills", "work"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join("prompts/p.md"), "Do it to {{path}}").unwrap();
        fs::write(root.join("flows/f.json"), r#"{"prompts":["p"]}"#).unwrap();
        for f in ["a.md", "b.md", "c.md"] {
            fs::write(root.join("work").join(f), "x").unwrap();
        }
        let agent = root.join("agent.sh");
        fs::write(&agent, format!("#!/bin/sh\n{script}\n")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
        let mut config = Config {
            default_brand: "fake".into(),
            ..Config::default()
        };
        for (id, bin) in [
            ("fake", agent.display().to_string()),
            ("good", "/bin/cat".to_string()),
        ] {
            config.custom_brands.push(CustomBrand {
                id: id.into(),
                binary: bin,
                args: vec![],
                version_args: vec![],
            });
        }
        (
            Workspace {
                home: root.clone(),
                config,
            },
            root,
        )
    }

    fn run_flow(ws: &Workspace, root: &std::path::Path, x: ExecOptions) -> Report {
        let cat = Catalog::load(ws);
        let flow = cat.flow("f").unwrap().clone();
        let base = RunOptions {
            paths: vec![root.join("work/*.md").display().to_string()],
            ..Default::default()
        };
        run(ws, &cat, &flow, &base, &x).unwrap()
    }

    #[test]
    fn each_parallel_units_all_succeed() {
        let (ws, root) = fixture("each", "cat > /dev/null; echo done");
        let x = ExecOptions {
            each: true,
            jobs: 3,
            capture: true,
            quiet: true,
            ..Default::default()
        };
        let r = run_flow(&ws, &root, x);
        assert!(r.ok, "{r:?}");
        assert_eq!(r.totals.units, 3);
        assert!(r.units.iter().all(|u| u.output() == Some("done\n")));
    }

    #[test]
    fn retries_then_falls_back() {
        let (ws, root) = fixture("fallback", "cat > /dev/null; echo boom >&2; exit 2");
        let x = ExecOptions {
            retries: Some(1),
            fallback: vec!["good".into()],
            capture: true,
            quiet: true,
            retry_delay: Some(Duration::ZERO),
            ..Default::default()
        };
        let r = run_flow(&ws, &root, x);
        assert!(r.ok);
        let unit = &r.units[0];
        assert_eq!(unit.brand.as_deref(), Some("good"));
        let tries: Vec<(&str, bool)> = unit
            .attempts
            .iter()
            .map(|a| (a.brand.as_str(), a.ok))
            .collect();
        assert_eq!(tries, [("fake", false), ("fake", false), ("good", true)]);
        assert!(unit.attempts[0].steps[0]
            .error
            .as_deref()
            .unwrap()
            .contains("boom"));
    }

    /// Records every observer event, for asserting the sequence.
    #[derive(Default)]
    struct Events(Mutex<Vec<String>>);
    impl Observer for Events {
        fn planned(&self, units: usize) {
            self.0.lock().unwrap().push(format!("planned {units}"));
        }
        fn attempt_started(&self, index: usize, brand: &str, attempt: u32) {
            self.0
                .lock()
                .unwrap()
                .push(format!("attempt {index} {brand} {attempt}"));
        }
        fn unit_finished(&self, index: usize, _label: &str, unit: &UnitReport) {
            self.0
                .lock()
                .unwrap()
                .push(format!("finished {index} {}", unit.ok));
        }
    }

    #[test]
    fn observer_sees_retries_and_fallback() {
        let (ws, root) = fixture("observer", "cat > /dev/null; exit 2");
        let cat = Catalog::load(&ws);
        let flow = cat.flow("f").unwrap().clone();
        let base = RunOptions {
            paths: vec![root.join("work/a.md").display().to_string()],
            ..Default::default()
        };
        let x = ExecOptions {
            retries: Some(1),
            fallback: vec!["good".into()],
            capture: true,
            quiet: true,
            retry_delay: Some(Duration::ZERO),
            ..Default::default()
        };
        let events = Events::default();
        let r = run_observed(&ws, &cat, &flow, &base, &x, &events).unwrap();
        assert!(r.ok);
        let log = events.0.into_inner().unwrap();
        assert_eq!(
            log,
            [
                "planned 1",
                "attempt 0 fake 1",
                "attempt 0 fake 2",
                "attempt 0 good 1",
                "finished 0 true"
            ]
        );
    }

    #[test]
    fn agent_can_fail_a_step_itself() {
        let (ws, root) = fixture("declared", "cat > /dev/null; echo 'Looked everywhere.'; echo 'AUTO_FAILED: the notes file is empty'");
        let x = ExecOptions {
            capture: true,
            quiet: true,
            ..Default::default()
        };
        let r = run_flow(&ws, &root, x);
        assert!(!r.ok);
        let err = r.units[0].failure();
        assert!(err.contains("the notes file is empty"), "{err}");
        assert_eq!(declared_failure("all good\nno marker"), None);
        assert_eq!(declared_failure("**AUTO_FAILED: x**").as_deref(), Some("x"));
    }

    #[test]
    fn declared_outputs_must_be_produced() {
        // The agent writes its output only when told "write" via the prompt.
        let (ws, root) = fixture(
            "outputs",
            "if grep -q write; then echo made > \"$AUTO_TARGETS.out\"; fi",
        );
        fs::write(
            root.join("flows/g.json"),
            r#"{"prompts":["w"],"outputs":["{{path}}.out"]}"#,
        )
        .unwrap();
        fs::write(
            root.join("flows/h.json"),
            r#"{"prompts":["p"],"outputs":["{{path}}.out"]}"#,
        )
        .unwrap();
        fs::write(root.join("prompts/w.md"), "Please write {{path}}").unwrap();
        let cat = Catalog::load(&ws);
        let base = RunOptions {
            paths: vec![root.join("work/a.md").display().to_string()],
            ..Default::default()
        };
        let x = ExecOptions {
            capture: true,
            quiet: true,
            ..Default::default()
        };

        let ok = run(&ws, &cat, cat.flow("g").unwrap(), &base, &x).unwrap();
        assert!(ok.ok, "{:?}", ok.units[0].failure());

        let _ = fs::remove_file(root.join("work/a.md.out"));
        let missing = run(&ws, &cat, cat.flow("h").unwrap(), &base, &x).unwrap();
        assert!(!missing.ok);
        assert!(missing.units[0]
            .failure()
            .contains("expected output was not produced"));
    }

    #[test]
    fn must_edit_fails_when_no_target_changed() {
        // The agent "succeeds" without touching anything: with must_edit, a failure.
        let (ws, root) = fixture(
            "mustedit",
            "cat > /dev/null; echo 'I could not open the file, sorry.'",
        );
        fs::write(
            root.join("flows/m.json"),
            r#"{"prompts":["p"],"must_edit":true}"#,
        )
        .unwrap();
        let cat = Catalog::load(&ws);
        let base = RunOptions {
            paths: vec![root.join("work/a.md").display().to_string()],
            ..Default::default()
        };
        let x = ExecOptions {
            capture: true,
            quiet: true,
            ..Default::default()
        };
        let r = run(&ws, &cat, cat.flow("m").unwrap(), &base, &x).unwrap();
        assert!(!r.ok);
        assert!(
            r.units[0].failure().contains("no target file was changed"),
            "{}",
            r.units[0].failure()
        );

        // An agent that edits the target passes.
        let (ws, root) = fixture(
            "mustedit-ok",
            "cat > /dev/null; echo edited >> \"$AUTO_TARGETS\"",
        );
        fs::write(
            root.join("flows/m.json"),
            r#"{"prompts":["p"],"must_edit":true}"#,
        )
        .unwrap();
        let cat = Catalog::load(&ws);
        let base = RunOptions {
            paths: vec![root.join("work/a.md").display().to_string()],
            ..Default::default()
        };
        let r = run(&ws, &cat, cat.flow("m").unwrap(), &base, &x).unwrap();
        assert!(r.ok, "{}", r.units[0].failure());
    }

    #[test]
    fn outputs_outside_the_workdir_get_write_access() {
        let (ws, root) = fixture("access", "cat > /dev/null");
        let elsewhere = std::env::temp_dir().join(format!("auto-elsewhere-{}", std::process::id()));
        fs::create_dir_all(&elsewhere).unwrap();
        let flow_json = format!(
            r#"{{"prompts":["p"],"workdir":"work","outputs":["{}/deck.html"]}}"#,
            elsewhere.display()
        );
        fs::write(root.join("flows/o.json"), flow_json).unwrap();
        let cat = Catalog::load(&ws);
        let base = RunOptions {
            paths: vec![root.join("work/a.md").display().to_string()],
            ..Default::default()
        };
        let plan = compose::plan(&ws, &cat, cat.flow("o").unwrap(), &base).unwrap();
        assert!(
            plan.warnings
                .iter()
                .any(|w| w.contains("outside the work folder")),
            "{:?}",
            plan.warnings
        );
        assert!(plan.steps[0].request.add_dirs.contains(&elsewhere));
        assert!(plan.steps[0].request.prompt.contains("# Expected output"));
    }

    #[test]
    fn failing_check_fails_the_run() {
        let (ws, root) = fixture("check", "cat > /dev/null");
        let x = ExecOptions {
            check: Some("test -n \"$AUTO_TARGETS\" && exit 1".into()),
            capture: true,
            quiet: true,
            ..Default::default()
        };
        let r = run_flow(&ws, &root, x);
        assert!(!r.ok);
        assert!(r.units[0].failure().contains("check"));
    }
}
