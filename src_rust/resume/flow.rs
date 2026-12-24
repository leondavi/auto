//! Resuming a flow run: keep the units that succeeded, run the others
//! again (or recheck them), and record the result as a new run linked to
//! the old one.

use std::path::Path;
use std::time::{Duration, Instant, UNIX_EPOCH};

use anyhow::{bail, Context, Result};

use super::units::{self, Before, Work};
use super::{Lock, ResumeOptions};
use crate::catalog::{Catalog, Flow};
use crate::cli::FlowArgs;
use crate::compose::{self, RunOptions};
use crate::config::Workspace;
use crate::exec::report::{Report, UnitReport};
use crate::exec::{self, ExecOptions, FailedOn, Planned, Recheck};
use crate::history::{self, Recorder, ResumeMeta, RunRecord, Status};
use crate::term;

pub(super) fn resume(ws: &Workspace, record: &RunRecord, o: ResumeOptions) -> Result<()> {
    let id = record.id.clone();
    refuse(record, &o)?;
    let correction = o.overrides.note.clone().filter(|n| !n.trim().is_empty());
    // `-j 1` must win over the original run's `-j 4` (fewer at once is the
    // fix for an agent's rate limit), so a given --jobs always counts.
    let jobs = o.overrides.jobs;
    let _lock = Lock::take(&ws.home, &id, "run")?;
    // Another resume may have finished with this run while we waited.
    let record = &super::reread(&ws.home, record)?;
    refuse(record, &o)?;

    // Run where, and with the auto home, it ran before.
    if !record.cwd.is_empty() {
        std::env::set_current_dir(&record.cwd)
            .with_context(|| format!("run {id} ran in {}, which is gone", record.cwd))?;
    }
    let ws = if record.home.is_empty() {
        ws.clone()
    } else {
        Workspace::load(Some(Path::new(&record.home)))?
    };
    let cat = Catalog::load(&ws);
    let flow = cat
        .require_flow(&record.flow)
        .with_context(|| format!("run {id} ran the flow {}", record.flow))?;
    if flow.is_chain() {
        bail!(
            "{} is a chain now, and run {id} was a flow run — run it again instead",
            flow.name
        );
    }
    let mut args = crate::chain::resume::options(record, o.overrides);
    args.each = record.meta.each;
    args.jobs = Some(jobs.unwrap_or(record.meta.jobs).max(1));

    let mut work = units::work_out(record, flow)?;
    if work.redo.is_empty() {
        bail!("every unit of run {id} succeeded — nothing to resume");
    }
    let mut base = run_options(&args);
    // Options that can't work are refused before the old run is marked as
    // resumed: a typo must not leave a run that knows nothing of the
    // failures (and repeats the typo when resumed in turn).
    exec::check_brands(&ws, flow, &base, &args.fallback)?;
    let budget =
        exec::budget::from_options(args.max_cost, flow.max_cost, args.raise_cost, args.json)?;
    // With --each, each unit is one exact file (never a pattern again).
    base.literal = record.meta.each;
    let checks = exec::checks_of(flow.check.as_deref(), args.check.as_deref());
    if o.recheck && checks.is_empty() && flow.outputs.is_empty() && !flow.must_edit {
        bail!(
            "{} has no check, `outputs` or `must_edit`, so there is nothing to recheck — \
             pass --check \"<command>\", or resume without --recheck to run the agent",
            flow.name
        );
    }
    for r in &mut work.redo {
        let notes = units::old_notes(&ws.home, record, r.spec.index, &r.spec.paths);
        r.spec.previous = units::with_notes(&id, units::context(&id, &r.before), &notes);
    }
    // The agent the resume starts with, by its canonical id (`--brand
    // Claude` is `claude`), to match the agents recorded on the units.
    let first = args
        .brand
        .clone()
        .or_else(|| flow.brand.clone())
        .unwrap_or_else(|| ws.config.default_brand.clone());
    let first = crate::brands::find(&ws.config, &first).map_or(first, |b| b.id().to_string());
    // Why units start fresh after all (`--continue`): on the terminal, or
    // in the JSON (`warnings`).
    let mut warnings = Vec::new();
    if o.continue_conversation {
        warnings = units::conversations(&ws, &cat, flow, &base, &first, &mut work.redo);
        if !args.json {
            for w in &warnings {
                term::warn(w);
            }
        }
        // A reopened conversation is sent only what went wrong (it has the
        // task and the run's note already): a note added now goes with it.
        if let Some(note) = &correction {
            for r in work
                .redo
                .iter_mut()
                .filter(|r| r.spec.conversation.is_some())
            {
                let text = r.spec.previous.get_or_insert_with(String::new);
                text.push_str(&format!("\n\nWhen resuming: {}", note.trim()));
            }
        }
    }
    let meta = ResumeMeta {
        recheck: o.recheck,
        continue_conversation: o.continue_conversation,
        note: correction,
        kept: work.kept.len(),
        redone: work.redo.len(),
    };
    if !args.json {
        intro(record, &work, &meta);
    }
    if args.dry_run {
        if args.json {
            let checks = exec::checks_of(flow.check.as_deref(), args.check.as_deref());
            return dry_run_json(
                &ws, &cat, flow, &base, &work, &meta, record, &checks, &warnings,
            );
        }
        return dry_run(&ws, &cat, flow, &base, &work, o.recheck);
    }
    exec::check_depth()?;

    let started = Instant::now();
    let tags = history::run_tags(&args.tags);
    let origin = o.origin.unwrap_or(history::Origin::Cli);
    let recorder = Recorder::start(
        &ws.home,
        new_record(record, flow, &work, &args, meta, &tags, origin),
    );
    // Mark the old run now, so a resume that is itself stopped can't leave
    // the old run to be resumed a second time.
    if let Some(rec) = &recorder {
        let new = rec.id();
        history::annotate(&ws.home, &id, |r| r.resumed_by = Some(new.clone()));
    }
    let observer: &dyn exec::Observer = match &recorder {
        Some(r) => r,
        None => &exec::NoObserver,
    };
    let fresh = if o.recheck {
        recheck(
            &ws, &cat, flow, &base, &work, &checks, &first, &args, observer,
        )
    } else {
        match rerun(&ws, &cat, flow, &base, &work, &args, budget, observer) {
            Ok(units) => units,
            Err(e) => {
                if let Some(rec) = &recorder {
                    rec.fail(&format!("{e:#}"));
                }
                return Err(e);
            }
        }
    };
    let mut report = merge(flow, &work, fresh, started);
    report.tags = tags;
    report.resumed_from = Some(id);
    report.warnings = warnings;
    if let Some(rec) = &recorder {
        rec.finish(&report);
    }
    crate::actions::conclude(report, recorder.as_ref(), flow, &args)
}

/// Runs a flow resume doesn't take, and options it can't change.
pub(super) fn refuse(record: &RunRecord, o: &ResumeOptions) -> Result<()> {
    let id = &record.id;
    match record.status {
        Some(Status::Running) => bail!("run {id} is still running"),
        Some(Status::Done) => bail!("every unit of run {id} succeeded — nothing to resume"),
        Some(Status::Error) if !record.did_work() => bail!(
            "run {id} failed before any agent started ({}), so there is nothing to resume — fix that, then run the flow again",
            record
                .error
                .as_deref()
                .map(|e| crate::exec::report::one_line(e, 160))
                .unwrap_or_else(|| "no reason recorded".into())
        ),
        _ => {}
    }
    if let (Some(by), false) = (&record.resumed_by, o.again) {
        bail!("run {id} was already resumed as {by} — resume that one, or pass --again");
    }
    if let Some(h) = record.tags.iter().find_map(|t| t.strip_prefix("handover:")) {
        bail!("run {id} is part of handover {h} — continue it with `auto takeover {h}` or `auto handover`");
    }
    if o.from.is_some() || o.as_is {
        bail!("--from and --as-is are for chains; run {id} is a flow run");
    }
    let x = &o.overrides;
    if !x.paths.is_empty() || x.per_unit() || !x.then.is_empty() {
        bail!("auto resume continues the recorded run: --path, --each and --then can't be changed (run the flow again instead)");
    }
    Ok(())
}

/// Run the redone units with their agents. Returns them with their index.
#[allow(clippy::too_many_arguments)]
fn rerun(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    base: &RunOptions,
    work: &Work,
    args: &FlowArgs,
    budget: Option<std::sync::Arc<exec::budget::Budget>>,
    observer: &dyn exec::Observer,
) -> Result<Vec<(usize, UnitReport)>> {
    let x = ExecOptions {
        jobs: args.jobs(),
        retries: args.retries,
        fallback: args.fallback.clone(),
        timeout: args.timeout.map(Duration::from_secs),
        check: args.check.clone(),
        capture: args.json || args.report.is_some() || args.markdown.is_some() || args.jobs() > 1,
        quiet: args.json,
        budget,
        units: Some(Planned {
            units: work.redo.iter().map(|r| r.spec.clone()).collect(),
            total: work.planned.len(),
        }),
        ..ExecOptions::default()
    };
    let report = exec::run_observed(ws, cat, flow, base, &x, observer)?;
    Ok(work
        .redo
        .iter()
        .map(|r| r.spec.index)
        .zip(report.units)
        .collect())
}

/// `--recheck`: every redone unit, judged as its files are now.
#[allow(clippy::too_many_arguments)]
fn recheck(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    base: &RunOptions,
    work: &Work,
    checks: &[String],
    first: &str,
    args: &FlowArgs,
    observer: &dyn exec::Observer,
) -> Vec<(usize, UnitReport)> {
    let at = |ms: u64| UNIX_EPOCH + Duration::from_millis(ms);
    work.redo
        .iter()
        .map(|r| {
            let label = r.spec.paths.join(", ");
            observer.unit_started(r.spec.index, &label);
            let recorded = r.before.recorded();
            let job = Recheck {
                spec: &r.spec,
                failed_on: FailedOn::of(recorded.map(|u| &u.report)),
                started: at(recorded.map_or(0, |u| u.started_at)),
                finished: at(recorded.map_or(0, |u| u.finished_at)),
                brand: recorded
                    .and_then(|u| u.report.brand.clone())
                    .unwrap_or_else(|| first.to_string()),
                never_worked: match &r.before {
                    Before::Failed(u) => exec::never_worked(&u.report),
                    before => Some(before.why()),
                },
            };
            let unit = exec::recheck_unit(
                ws,
                cat,
                flow,
                base,
                &job,
                checks,
                args.timeout.map(Duration::from_secs),
            );
            observer.unit_finished(r.spec.index, &label, &unit);
            (r.spec.index, unit)
        })
        .collect()
}

/// The whole run: the kept units and the ones just run, in their order.
fn merge(flow: &Flow, work: &Work, fresh: Vec<(usize, UnitReport)>, started: Instant) -> Report {
    let mut units: Vec<(usize, UnitReport)> = work
        .kept
        .iter()
        .filter_map(|(i, v)| {
            let mut u: UnitReport = serde_json::from_value(v.clone()).ok()?;
            u.reused = true;
            Some((*i, u))
        })
        .chain(fresh)
        .collect();
    units.sort_by_key(|(i, _)| *i);
    Report::new(
        &flow.name,
        units.into_iter().map(|(_, u)| u).collect(),
        started.elapsed(),
    )
}

fn run_options(args: &FlowArgs) -> RunOptions {
    RunOptions {
        session: None,
        paths: args.paths.clone(),
        literal: false,
        vars: args.vars.clone(),
        defaults: Vec::new(),
        brand: args.brand.clone(),
        model: args.model.clone(),
        autonomy: args.autonomy,
        note: args.note.clone(),
        passthrough: args.passthrough.clone(),
        dirs: crate::dirspec::from_flags(&args.dirs, &args.read_dirs),
        workdir: None,
        kat_produce: None,
        kat_findings: None,
        kat_update: None,
        chain_tools: None,
        max_cost: args.max_cost,
        continues: None,
    }
}

/// The new run's record, with the kept units already in it.
fn new_record(
    old: &RunRecord,
    flow: &Flow,
    work: &Work,
    args: &FlowArgs,
    resume: ResumeMeta,
    tags: &[String],
    origin: history::Origin,
) -> RunRecord {
    let mut meta = old.meta.clone();
    meta.brand = args.brand.clone();
    meta.model = args.model.clone();
    meta.autonomy = args.autonomy.map(|a| a.label().to_string());
    meta.jobs = args.jobs();
    meta.retries = args.retries;
    meta.fallback = args.fallback.clone();
    meta.timeout = args.timeout;
    meta.check = args.check.clone();
    meta.vars = args.vars.clone();
    meta.note = args.note.clone();
    meta.dirs = crate::dirspec::from_flags(&args.dirs, &args.read_dirs);
    meta.passthrough = args.passthrough.clone();
    meta.max_cost = args.max_cost;
    meta.raise_cost = args.raise_cost;
    meta.resume = Some(resume);
    let kept = work.kept.len();
    RunRecord {
        kind: "flow".into(),
        flow: flow.name.clone(),
        description: flow.description.clone(),
        source: history::source_label(origin, |k| std::env::var(k).ok()).into(),
        tags: tags.to_vec(),
        cwd: old.cwd.clone(),
        brand: work
            .kept
            .iter()
            .find_map(|(_, v)| v.get("brand")?.as_str().map(String::from)),
        meta,
        units_total: work.planned.len(),
        units_done: kept,
        units_ok: kept,
        planned: work.planned.clone(),
        units: work.kept.iter().map(|(_, v)| v.clone()).collect(),
        resumed_from: Some(old.id.clone()),
        root: Some(old.root.clone().unwrap_or_else(|| old.id.clone())),
        ..RunRecord::default()
    }
}

/// "◆ resuming …": what is kept and what runs again, and why.
fn intro(record: &RunRecord, work: &Work, meta: &ResumeMeta) {
    // Only the units that really go back into a conversation are counted
    // as continuing (the others start fresh: see the warnings).
    let continuing = work
        .redo
        .iter()
        .filter(|r| r.spec.conversation.is_some())
        .count();
    let how = if meta.recheck {
        "to recheck (no agent)".to_string()
    } else if meta.continue_conversation && continuing == work.redo.len() {
        "to continue in their conversations".to_string()
    } else if meta.continue_conversation {
        format!("to run again ({continuing} in their own conversations)")
    } else {
        "to run again".to_string()
    };
    eprintln!(
        "{} resuming {} ({}): {} kept, {} {how}",
        term::accent("◆"),
        record.flow,
        record.id,
        work.kept.len(),
        work.redo.len()
    );
    let here = Path::new(&record.cwd);
    for r in &work.redo {
        let shown: Vec<String> = r
            .spec
            .paths
            .iter()
            .map(|p| {
                Path::new(p)
                    .strip_prefix(here)
                    .map_or(p.clone(), |rel| rel.display().to_string())
            })
            .collect();
        let shown = if shown.is_empty() {
            "(the flow's files)".to_string()
        } else {
            shown.join(", ")
        };
        eprintln!(
            "  {} {shown}  {}",
            term::muted("↻"),
            term::muted(&r.before.why())
        );
    }
    if let Some(note) = &meta.note {
        eprintln!("  {} {}", term::muted("note:"), note.trim());
    }
}

/// `--dry-run --json`: what a resume keeps, what it runs again (each
/// unit's reason and the text added to its prompt), and the plan of the
/// first unit it runs, as one `kind: "resume_dry_run"` object.
#[allow(clippy::too_many_arguments)]
fn dry_run_json(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    base: &RunOptions,
    work: &Work,
    meta: &ResumeMeta,
    record: &RunRecord,
    checks: &[String],
    warnings: &[String],
) -> Result<()> {
    let kept: Vec<serde_json::Value> = work
        .kept
        .iter()
        .map(|(i, u)| serde_json::json!({ "index": i, "targets": u["targets"] }))
        .collect();
    let redo: Vec<serde_json::Value> = work
        .redo
        .iter()
        .map(|r| {
            serde_json::json!({
                "index": r.spec.index,
                "targets": r.spec.paths,
                "reason": r.before.why(),
                "previous": r.spec.previous,
                "conversation": r.spec.conversation.as_ref().map(|(brand, id)| {
                    serde_json::json!({ "brand": brand, "id": id })
                }),
            })
        })
        .collect();
    // The first unit's plan, as `auto <flow> --dry-run --json` gives it
    // (none for --recheck: no agent runs).
    let plan = match work.redo.first().filter(|_| !meta.recheck) {
        Some(first) => {
            let opts = RunOptions {
                paths: first.spec.paths.clone(),
                ..base.clone()
            };
            let plan = compose::plan(ws, cat, flow, &opts)?;
            exec::dry_run_json(ws, &plan, checks)?
        }
        None => serde_json::Value::Null,
    };
    term::json(&serde_json::json!({
        "kind": "resume_dry_run",
        "resumes": "flow",
        "id": record.id,
        "flow": flow.name,
        "recheck": meta.recheck,
        "continue": meta.continue_conversation,
        "note": meta.note,
        "kept": kept,
        "redo": redo,
        "warnings": warnings,
        "plan": plan,
    }))
}

/// `--dry-run`: the context the first redone unit would get, and its plan.
fn dry_run(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    base: &RunOptions,
    work: &Work,
    recheck: bool,
) -> Result<()> {
    let Some(first) = work.redo.first() else {
        return Ok(());
    };
    if recheck {
        term::dim("--recheck runs no agent: each unit's check runs, and its outputs and must_edit are judged where they failed");
        return Ok(());
    }
    if let Some(text) = &first.spec.previous {
        term::section("added to the prompt (first attempt)", text);
    }
    if let Some((brand, id)) = &first.spec.conversation {
        term::dim(&format!(
            "continues {brand} conversation {id}: only the text above is sent (the conversation already holds the task)"
        ));
    }
    if matches!(first.before, Before::NotStarted) && work.redo.len() == 1 {
        term::dim("this unit never started, so it runs as it would have");
    }
    let opts = RunOptions {
        paths: first.spec.paths.clone(),
        ..base.clone()
    };
    let plan = compose::plan(ws, cat, flow, &opts)?;
    exec::dry_run(ws, &plan)
}
