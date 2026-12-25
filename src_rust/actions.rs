//! CLI handlers for the "doing" commands: running flows (with automation
//! options), comparing agents, exporting to native formats, teaching agents,
//! and creating flows with an agent. Each handler turns parsed arguments
//! into calls on the backbone modules and prints the result.

use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};

use crate::authoring::{self, Place, Proposal};
use crate::catalog::Catalog;
use crate::cli::FlowArgs;
use crate::compare::{self, CompareOptions};
use crate::compose::{self, RunOptions};
use crate::config::Workspace;
use crate::exec::{self, ExecOptions};
use crate::export::{self, ExportOptions};
use crate::history::{self, Origin, Recorder, RunMeta, RunRecord};
use crate::term;

mod place;

/// What composing one run of a flow takes from its options (shared with
/// the UI's check before a run, `ui::preflight`).
pub fn run_options(args: &FlowArgs) -> RunOptions {
    RunOptions {
        session: None,
        paths: args.paths.clone(),
        literal: false,
        vars: args.vars.clone(),
        defaults: args.var_defaults.clone(),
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

/// `auto <flow>` / `auto run <flow>`.
pub fn run_flow(ws: &Workspace, name: &str, args: FlowArgs, origin: Origin) -> Result<()> {
    crate::commands::check_brand(ws, args.brand.as_deref())?;
    for b in &args.fallback {
        crate::commands::check_brand(ws, Some(b))?;
    }
    let cat = Catalog::load(ws);
    let flow = cat.require_flow(name)?;
    // A chain flow, or `--then`: run the links with checked handovers.
    if let Some(chain) = crate::chain::Chain::from_run(flow, &args.then) {
        return crate::chain::run(ws, &cat, chain, args, origin);
    }
    let jobs = args.jobs();
    let meta = RunMeta {
        brand: args.brand.clone(),
        model: args.model.clone(),
        autonomy: args.autonomy.map(|a| a.label().to_string()),
        each: args.per_unit(),
        batch: args.batch,
        jobs,
        retries: args.retries,
        fallback: args.fallback.clone(),
        timeout: args.timeout,
        check: args.check.clone(),
        paths: args.paths.clone(),
        vars: args.vars.clone(),
        var_defaults: Vec::new(),
        note: args.note.clone(),
        passthrough: args.passthrough.clone(),
        dirs: crate::dirspec::from_flags(&args.dirs, &args.read_dirs),
        then: vec![],
        max_cost: args.max_cost.or(flow.max_cost),
        raise_cost: args.raise_cost,
        resume: None,
        saved_chain: None,
    };
    let base = run_options(&args);
    warn_ignored(&args, flow.max_cost.is_some());

    if args.dry_run {
        return dry_run_flow(ws, &cat, flow, &base, &args);
    }

    exec::check_depth()?;
    // What the command line must give (a target, a variable) is checked
    // before the run is recorded: a mistake there is no failed run.
    let whole =
        compose::plan(ws, &cat, flow, &base).map_err(|e| explain_missing(e, &args.paths))?;
    if !args.per_unit() {
        if let Some(w) = exec::one_target_warning(&cat, flow, &whole) {
            term::warn(&w);
        }
    }
    for w in compose::unused_vars(
        &cat,
        &[flow],
        &args.vars,
        &args.check.as_deref().into_iter().collect::<Vec<_>>(),
    ) {
        term::warn(&w);
    }
    // So are `--each` and `--batch` mistakes (no targets, a prompt that
    // names one file): the units are worked out now, and these are the
    // ones that run.
    let (units, unit_warnings) = exec::split_units(
        &cat,
        flow,
        &base,
        args.per_unit(),
        args.batch.map_or(1, |n| n as usize),
        args.check.as_deref(),
    )?;
    for w in &unit_warnings {
        term::warn(w);
    }
    let wants_report = args.json || args.report.is_some() || args.markdown.is_some();
    // What the end of the run needs, before `args` is taken apart.
    let ending = FlowArgs {
        json: args.json,
        report: args.report.clone(),
        markdown: args.markdown.clone(),
        check: args.check.clone(),
        ..FlowArgs::default()
    };
    let x = ExecOptions {
        each: args.per_unit(),
        batch: args.batch.map_or(1, |n| n as usize),
        jobs,
        retries: args.retries,
        fallback: args.fallback,
        timeout: args.timeout.map(Duration::from_secs),
        check: args.check,
        // Reports need the agents' output and usage, so capture it.
        capture: wants_report || jobs > 1,
        quiet: args.json,
        budget: exec::budget::from_options(
            args.max_cost,
            flow.max_cost,
            args.raise_cost,
            args.json,
        )?,
        units: Some(exec::Planned::of(units.clone())),
        ..ExecOptions::default()
    };
    // A streamed run shows its plan's warnings in its header. Any other
    // (captured for a report, several units, a pipe or an agent reading
    // stdout) says them here, once for the whole run, and its report
    // carries them: an unfilled placeholder or a folder not shared must
    // not go unsaid because nobody watches a terminal.
    let warnings: Vec<String> = if exec::streams(&x, units.len()) {
        Vec::new()
    } else {
        let mut all = unit_warnings.clone();
        for w in &whole.warnings {
            if !all.contains(w) {
                term::warn(w);
                all.push(w.clone());
            }
        }
        all
    };
    let x = ExecOptions {
        warned: warnings.clone(),
        ..x
    };
    let tags = history::run_tags(&args.tags);
    // Record the run for the dashboard (never fails the run itself).
    let recorder = Recorder::start(
        &ws.home,
        RunRecord {
            flow: flow.name.clone(),
            description: flow.description.clone(),
            source: history::source_label(origin, |k| std::env::var(k).ok()).into(),
            tags: tags.clone(),
            cwd: std::env::current_dir()
                .map(|d| d.display().to_string())
                .unwrap_or_default(),
            meta,
            ..RunRecord::default()
        },
    );
    if let Some(url) = crate::dashboard::local_url() {
        if let Some(rec) = &recorder {
            eprintln!(
                "{}",
                term::muted(&format!("watch live: {url}#/runs/{}", rec.id()))
            );
        }
    }
    let observer: &dyn exec::Observer = match &recorder {
        Some(r) => r,
        None => &exec::NoObserver,
    };
    observer.planned(&units);
    let report = match exec::run_observed(ws, &cat, flow, &base, &x, observer) {
        Ok(mut report) => {
            report.tags = tags.clone();
            report.warnings = warnings;
            if let Some(rec) = &recorder {
                rec.finish(&report);
            }
            report
        }
        Err(e) => {
            if let Some(rec) = &recorder {
                rec.fail(&format!("{e:#}"));
            }
            return Err(e);
        }
    };

    conclude(report, recorder.as_ref(), flow, &ending)
}

/// `auto <flow> --dry-run`: the plan of the run's first unit (with
/// `--each` or `--batch`, how many there are), refused where the real run
/// would refuse.
fn dry_run_flow(
    ws: &Workspace,
    cat: &Catalog,
    flow: &crate::catalog::Flow,
    base: &RunOptions,
    args: &FlowArgs,
) -> Result<()> {
    let whole = compose::plan(ws, cat, flow, base).map_err(|e| explain_missing(e, &args.paths))?;
    let batch = args.batch.map_or(1, |n| n as usize);
    let (units, mut warnings) = exec::split_units(
        cat,
        flow,
        base,
        args.per_unit(),
        batch,
        args.check.as_deref(),
    )?;
    let extra: Vec<&str> = args.check.as_deref().into_iter().collect();
    warnings.extend(compose::unused_vars(cat, &[flow], &args.vars, &extra));
    let mut plan = if args.per_unit() {
        let first = RunOptions {
            paths: units[0].clone(),
            ..base.clone()
        };
        compose::plan(ws, cat, flow, &first)?
    } else {
        warnings.extend(exec::one_target_warning(cat, flow, &whole));
        whole
    };
    for w in warnings {
        if !plan.warnings.contains(&w) {
            plan.warnings.push(w);
        }
    }
    if let Some(step) = plan.steps.first() {
        let autonomy = step.request.autonomy;
        let unchecked = compose::unchecked_edits(flow, autonomy, args.check.as_deref());
        plan.warnings.extend(unchecked);
    }
    plan.warnings
        .extend(exec::fallback_gaps(ws, cat, flow, base, &args.fallback));
    if args.json {
        let checks = exec::checks_of(flow.check.as_deref(), args.check.as_deref());
        let mut value = exec::dry_run_json(ws, &plan, &checks)?;
        value["units"] = units.len().into();
        value["batch"] = args.batch.into();
        return term::json(&value);
    }
    if args.per_unit() {
        term::dim(&exec::units_line(&units, args.batch));
    }
    exec::dry_run(ws, &plan)
}

/// Options given that do nothing in this run: say so instead of ignoring
/// them silently.
fn warn_ignored(args: &FlowArgs, flow_cap: bool) {
    if args.jobs.is_some_and(|j| j > 1) && !args.per_unit() {
        term::warn("--jobs does nothing without --each or --batch: this is one run (add --each to run one per file)");
    }
    if args.raise_cost.is_some() && args.max_cost.is_none() && !flow_cap {
        term::warn("--raise-cost does nothing without a cap: add --max-cost USD");
    }
}

/// A missing target when `--path` was given means its patterns matched
/// nothing: say that, not "pass --path".
pub fn explain_missing(err: anyhow::Error, paths: &[String]) -> anyhow::Error {
    let no_target = matches!(
        err.downcast_ref::<compose::Missing>(),
        Some(compose::Missing::Target { .. })
    );
    if no_target && !paths.is_empty() {
        let given: Vec<String> = paths.iter().map(|p| format!("'{p}'")).collect();
        return term::hinted(
            &format!("--path {} matched no files", given.join(", ")),
            "check the path or glob from this folder (quote globs: -p 'docs/*.md')",
        );
    }
    err
}

/// The end of a flow run (or a resumed one): print the report, write the
/// report files, say how to continue a failed run, and fail the command
/// when any unit failed.
pub fn conclude(
    mut report: exec::Report,
    recorder: Option<&Recorder>,
    flow: &crate::catalog::Flow,
    args: &FlowArgs,
) -> Result<()> {
    report.set_id(recorder.map(Recorder::id));
    report.live_notes = recorder.map(Recorder::live_notes).unwrap_or_default();
    // Resuming helps only when some work was done: a run that failed before
    // any agent started (a missing target or variable) is run again instead.
    let worked = report.units.iter().any(|u| {
        u.reused
            || u.attempts
                .iter()
                .any(|a| !a.steps.is_empty() || a.rechecked)
    });
    if !report.ok && worked {
        report.resume = report.run_id.as_ref().map(|id| format!("auto resume {id}"));
    }
    if args.json {
        term::json(&report)?;
    } else {
        report.print_summary();
        undelivered_notes(&report);
        if let Some(cmd) = &report.resume {
            resume_hint(&report, cmd, flow, args.check.is_some());
        } else if !report.ok {
            eprintln!(
                "\n  {}",
                term::muted("no agent ran: fix the cause above, then run the flow again")
            );
        }
    }
    let written = report_files(
        args.report.as_deref(),
        args.markdown.as_deref(),
        || Ok(serde_json::to_string_pretty(&report)? + "\n"),
        || report.markdown(),
    );
    if !report.ok {
        warn_unwritten(&written);
        bail!(
            "{} of {} runs failed",
            report.totals.failed,
            report.totals.units
        );
    }
    written
}

/// Notes added while the run went that no agent got before it ended.
fn undelivered_notes(report: &exec::Report) {
    let n = report
        .live_notes
        .iter()
        .filter(|n| n.status == crate::notes::Status::NotDelivered)
        .count();
    if n == 0 {
        return;
    }
    let what = if n == 1 {
        "1 note was not delivered".to_string()
    } else {
        format!("{n} notes were not delivered")
    };
    let see = report
        .run_id
        .as_ref()
        .map(|id| format!(" (see auto note --list {id})"))
        .unwrap_or_default();
    term::warn(&format!(
        "{what}: the run ended before an agent could take it{see}"
    ));
}

/// Write `--report` (JSON) and `--markdown` (appended), each one even if
/// the other fails; the first failure is returned.
fn report_files(
    report: Option<&Path>,
    markdown: Option<&Path>,
    json: impl FnOnce() -> Result<String>,
    md: impl FnOnce() -> String,
) -> Result<()> {
    let first = report.map(|path| json().and_then(|text| write_file(path, &text)));
    let second = markdown.map(|path| append_file(path, &md()));
    first.unwrap_or(Ok(())).and(second.unwrap_or(Ok(())))
}

/// A report file that couldn't be written, said beside a failed run's
/// own verdict (which stays the command's error).
fn warn_unwritten(written: &Result<()>) {
    if let Err(e) = written {
        term::warn(&format!("{e:#}"));
    }
}

/// How to continue a failed run: run the failed units again (the ones that
/// worked are kept), or check hand-made fixes without an agent.
fn resume_hint(report: &exec::Report, cmd: &str, flow: &crate::catalog::Flow, check: bool) {
    let kept = match report.totals.ok {
        0 => String::new(),
        1 => " (the 1 that worked is kept)".into(),
        n => format!(" (the {n} that worked are kept)"),
    };
    eprintln!("\n  fix it, then continue{kept}:");
    eprintln!("    {}", term::accent(cmd));
    eprintln!(
        "  {}",
        term::muted("add --note \"…\" to tell the agent what to do differently")
    );
    if check || flow.check.is_some() || !flow.outputs.is_empty() || flow.must_edit {
        eprintln!(
            "  {}",
            term::muted(
                "or, if you fixed the files by hand, check them without running the agent:"
            )
        );
        eprintln!("    {}", term::accent(&format!("{cmd} --recheck")));
    }
}

/// `auto compare`.
#[allow(clippy::too_many_arguments)]
pub fn compare(
    ws: &Workspace,
    flow: &str,
    mut opts: CompareOptions,
    tags: &[String],
    json: bool,
    report: Option<&Path>,
    markdown: Option<&Path>,
) -> Result<()> {
    let cat = Catalog::load(ws);
    let flow = cat.require_flow(flow)?;
    // Validate before recording, so mistakes don't show up as failed runs.
    if opts.brands.len() < 2 {
        bail!("compare needs at least two agents, e.g. --brands claude,gemini");
    }
    for b in &opts.brands {
        crate::commands::check_brand(ws, Some(b))?;
    }
    if opts.dry_run {
        return compare::dry_run(ws, &cat, flow, &opts, json);
    }
    exec::check_depth()?;
    opts.budget = exec::budget::from_options(opts.max_cost, flow.max_cost, None, json)?;
    let recorder = Recorder::start(
        &ws.home,
        RunRecord {
            kind: "compare".into(),
            flow: flow.name.clone(),
            description: format!("Compare: {}", opts.brands.join(" vs ")),
            tags: history::run_tags(tags),
            source: history::source_label(Origin::Cli, |k| std::env::var(k).ok()).into(),
            cwd: std::env::current_dir()
                .map(|d| d.display().to_string())
                .unwrap_or_default(),
            units_total: opts.brands.len(),
            meta: RunMeta {
                paths: opts.paths.clone(),
                check: opts.check.clone(),
                max_cost: opts.max_cost.or(flow.max_cost),
                ..RunMeta::default()
            },
            ..RunRecord::default()
        },
    );
    let observer: &dyn exec::Observer = match &recorder {
        Some(r) => r,
        None => &exec::NoObserver,
    };
    let cmp = match compare::compare(ws, &cat, flow, &opts, observer) {
        Ok(cmp) => cmp,
        Err(e) => {
            if let Some(rec) = &recorder {
                rec.fail(&format!("{e:#}"));
            }
            return Err(e);
        }
    };
    if let Some(rec) = &recorder {
        // Each agent that failed, and why.
        let failed: Vec<String> = cmp
            .entries
            .iter()
            .filter(|e| !e.ok)
            .map(|e| match &e.error {
                Some(why) => format!("{}: {}", e.brand, exec::report::one_line(why, 160)),
                None => e.brand.clone(),
            })
            .collect();
        let error = (!failed.is_empty()).then(|| format!("failed: {}", failed.join("; ")));
        rec.complete(failed.is_empty(), error, serde_json::to_value(&cmp).ok());
    }
    if json {
        term::json(&cmp)?;
    } else {
        cmp.print();
    }
    let written = report_files(
        report,
        markdown,
        || Ok(serde_json::to_string_pretty(&cmp)? + "\n"),
        || cmp.markdown(),
    );
    // Like a flow run: a failed agent makes the command fail (for CI).
    let failed = cmp.entries.iter().filter(|e| !e.ok).count();
    if failed > 0 {
        warn_unwritten(&written);
        bail!("{failed} of {} agents failed", cmp.entries.len());
    }
    written
}

/// The `auto export` command that rewrites what `--check` found stale:
/// the same flows, agents and place, with `--force`.
fn refresh_command(flows: &[String], opts: &ExportOptions) -> String {
    let mut line = String::from("auto export");
    for f in flows {
        line.push(' ');
        line.push_str(f);
    }
    if !(opts.brands.len() == 1 && opts.brands[0] == "all") {
        line.push_str(&format!(" --to {}", opts.brands.join(",")));
    }
    if opts.user {
        line.push_str(" --user");
    } else if std::env::current_dir().ok().as_deref() != Some(opts.out.as_path()) {
        line.push_str(&format!(" --out {}", opts.out.display()));
    }
    line.push_str(" --force");
    line
}

/// `auto export`.
pub fn export(ws: &Workspace, flows: &[String], opts: ExportOptions, json: bool) -> Result<()> {
    let written = export::export(ws, flows, &opts)?;
    if opts.check {
        let stale: Vec<_> = written
            .iter()
            .filter(|w| w.status == "out of date" || w.status == "missing")
            .cloned()
            .collect();
        if json {
            term::json(&written)?;
        } else {
            export::print(&stale, false);
        }
        if !stale.is_empty() {
            return Err(term::hinted(
                &format!(
                    "{} exported file(s) are missing or out of date",
                    stale.len()
                ),
                &format!("refresh them: {}", refresh_command(flows, &opts)),
            ));
        }
        if !json {
            term::success("exported commands and skills are up to date");
        }
        return Ok(());
    }
    if json {
        term::json(&written)?;
    } else {
        export::print(&written, opts.dry_run);
        if !opts.dry_run {
            println!(
                "\n  {} your flows now also work inside the agents — e.g. {} in Claude Code, {} in Gemini CLI.",
                term::green("✓"),
                term::accent("/<flow> <file>"),
                term::accent("/<flow> <file>")
            );
        }
    }
    Ok(())
}

/// `auto teach`: install the flow-authoring skill into the agents.
pub fn teach(ws: &Workspace, opts: ExportOptions) -> Result<()> {
    let written = install_teach_skill(ws, &opts)?;
    export::print(&written, false);
    println!(
        "\n  {} Now ask your agent, for example: {}",
        term::green("✓"),
        term::accent("\"make an auto flow that turns meeting notes into action items\"")
    );
    Ok(())
}

/// Install the "auto-flows" skill into the agents `opts` names (what
/// `auto teach` writes; the UI's Brands tab, `t`, too).
pub fn install_teach_skill(ws: &Workspace, opts: &ExportOptions) -> Result<Vec<export::Written>> {
    let (description, body) = authoring::teach_skill(ws);
    export::install_skill(ws, authoring::SKILL_NAME, &description, &body, opts)
}

/// `auto new <name> [--to <dir>]`.
pub fn new_flow(ws: &Workspace, name: &str, to: Option<&Path>) -> Result<()> {
    let place = place::from_arg(ws, to)?;
    for path in authoring::new_template_to(ws, name, &place)? {
        term::success(&format!("created {}", path.display()));
    }
    if place.searched(ws) {
        println!(
            "\n  Fill in the prompt, then try {}",
            term::accent(&format!("auto {name} --path <file> --dry-run"))
        );
    } else {
        println!("\n  Fill in the prompt, then try it.");
        place::print_how_to_run(ws, &place, name);
    }
    Ok(())
}

/// `auto create "<description>"`: the agent drafts, the user approves;
/// `to` saves into another folder (see `actions/place.rs`).
pub fn create(
    ws: &Workspace,
    description: &str,
    name: Option<&str>,
    brand: Option<&str>,
    yes: bool,
    to: Option<&Path>,
) -> Result<()> {
    exec::check_depth()?;
    let place = place::from_arg(ws, to)?;
    let brand = brand.map_or_else(|| ws.config.default_brand.clone(), str::to_string);
    crate::commands::check_brand(ws, Some(&brand))?;
    // Everything that can be refused before the agent drafts (and is paid).
    if let Some(n) = name {
        if !authoring::valid_name(n) {
            bail!("--name '{n}': use only a-z, 0-9, _ or - in flow names");
        }
        if let Some(why) = authoring::reserved(n) {
            bail!("--name {why}");
        }
        if Catalog::load(ws).flow(n).is_some() {
            bail!("--name: a flow named '{n}' already exists");
        }
    }
    let interactive = term::interactive();
    if !yes && !interactive {
        return Err(term::hinted(
            "`auto create` asks you to approve the draft, and there is no terminal to ask in (nothing was drafted)",
            "run it in a terminal, or pass --yes to save the draft without asking",
        ));
    }
    let mut feedback: Option<String> = None;
    let mut previous: Option<Proposal> = None;
    loop {
        eprintln!(
            "{} asking {} to draft the flow… (read-only, nothing is written yet)",
            term::accent("◆"),
            brand
        );
        let proposal = authoring::draft(
            ws,
            &brand,
            description,
            name,
            previous.as_ref().zip(feedback.as_deref()),
        )?;
        show_proposal(&place, &proposal);
        for note in authoring::reused_elsewhere(ws, &proposal, &place) {
            term::dim(&format!(
                "{note}: auto must find that folder too, wherever the flow runs"
            ));
        }
        let issues = authoring::problems_at(ws, &proposal, &place);
        for i in &issues {
            term::warn(i);
        }
        if yes {
            if !issues.is_empty() {
                return Err(term::hinted(
                    &format!("the draft can't be saved: {}", issues.join("; ")),
                    "run `auto create` again with a clearer description or --name, or run it in a terminal without --yes to revise the draft",
                ));
            }
            return save(ws, &proposal, &place);
        }
        let choice = ask(if issues.is_empty() {
            "Save it? [y]es · [r]evise · [n]o"
        } else {
            "[r]evise · [n]o"
        })?;
        match choice.as_str() {
            "y" | "yes" if issues.is_empty() => return save(ws, &proposal, &place),
            "r" | "revise" => {
                feedback = Some(ask("What should change?")?);
                previous = Some(proposal);
            }
            _ => {
                term::dim("discarded — nothing was written");
                return Ok(());
            }
        }
    }
}

fn save(ws: &Workspace, proposal: &Proposal, to: &Place) -> Result<()> {
    for path in authoring::save_to(ws, proposal, to)? {
        term::success(&format!("created {}", path.display()));
    }
    place::print_how_to_run(ws, to, &proposal.flow.name);
    Ok(())
}

/// Print a proposal the way the user reviews it: every file it would
/// write into `place`.
fn show_proposal(place: &Place, p: &Proposal) {
    // All of this is the agent's text: printed without control characters
    // (an escape sequence could rewrite the terminal), line by line so the
    // files still read as files.
    let lines = |text: &str| text.lines().map(term::plain).collect::<Vec<_>>().join("\n");
    println!(
        "\n{} {}  {}",
        term::accent("◆"),
        term::accent(&term::plain(&p.flow.name)),
        term::muted(&term::plain(&p.flow.description))
    );
    if !p.notes.trim().is_empty() {
        println!("\n  {}", lines(p.notes.trim()));
    }
    for (path, content) in authoring::preview_to(place, p) {
        term::section(
            &format!("new file · {}", term::plain(&path.display().to_string())),
            &lines(content.trim_end()),
        );
    }
    let reused: Vec<&String> = p
        .flow
        .prompts
        .iter()
        .chain(&p.flow.skills)
        .filter(|n| !p.prompts.iter().chain(&p.skills).any(|d| &&d.name == n))
        .collect();
    if !reused.is_empty() {
        println!(
            "  {} {}",
            term::muted("reuses:"),
            reused
                .iter()
                .map(|s| term::plain(s))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let usage = crate::exec::report::tokens(&p.usage);
    if usage != "—" {
        println!(
            "  {} {usage} tokens · {}",
            term::muted("drafting cost:"),
            crate::exec::report::cost(&p.usage)
        );
    }
}

fn ask(question: &str) -> Result<String> {
    eprint!("\n{} {question} ", term::accent("?"));
    io::stderr().flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    Ok(answer.trim().to_lowercase())
}

fn write_file(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    }
    fs::write(path, text).with_context(|| format!("writing {}", path.display()))
}

pub fn append_file(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    }
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .with_context(|| format!("opening {}", path.display()))?;
    writeln!(f, "{text}").with_context(|| format!("writing {}", path.display()))
}

/// Default export root: the current folder.
pub fn cwd_or(out: Option<PathBuf>) -> Result<PathBuf> {
    match out {
        Some(p) => Ok(p),
        None => std::env::current_dir().context("reading current directory"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_files_make_their_folders_and_fail_one_at_a_time() {
        let root = std::env::temp_dir().join(format!("auto-report-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (json, md) = (root.join("a/r.json"), root.join("b/c/r.md"));
        report_files(
            Some(&json),
            Some(&md),
            || Ok("{}".into()),
            || "# run".into(),
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&json).unwrap(), "{}");
        assert_eq!(fs::read_to_string(&md).unwrap(), "# run\n");
        // A report that can't be written (its folder is a file) doesn't
        // stop the markdown, and is the error returned.
        let blocked = root.join("a/r.json/x.json");
        let err = report_files(
            Some(&blocked),
            Some(&md),
            || Ok("{}".into()),
            || "# again".into(),
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("x.json") || format!("{err:#}").contains("r.json"));
        assert!(fs::read_to_string(&md).unwrap().ends_with("# again\n"));
        let _ = fs::remove_dir_all(&root);
    }
}
