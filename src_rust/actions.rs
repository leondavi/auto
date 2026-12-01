//! CLI handlers for the "doing" commands: running flows (with automation
//! options), comparing agents, exporting to native formats, teaching agents,
//! and creating flows with an agent. Each handler turns parsed arguments
//! into calls on the backbone modules and prints the result.

use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};

use crate::authoring::{self, Proposal};
use crate::catalog::Catalog;
use crate::cli::FlowArgs;
use crate::compare::{self, CompareOptions};
use crate::compose::{self, RunOptions};
use crate::config::Workspace;
use crate::exec::{self, ExecOptions};
use crate::export::{self, ExportOptions};
use crate::term;

/// `auto <flow>` / `auto run <flow>`.
pub fn run_flow(ws: &Workspace, name: &str, args: FlowArgs) -> Result<()> {
    crate::commands::check_brand(ws, args.brand.as_deref())?;
    for b in &args.fallback {
        crate::commands::check_brand(ws, Some(b))?;
    }
    let cat = Catalog::load(ws);
    let flow = cat.require_flow(name)?;
    let base = RunOptions {
        paths: args.paths,
        vars: args.vars,
        brand: args.brand,
        model: args.model,
        autonomy: args.autonomy,
        note: args.note,
        passthrough: args.passthrough,
        workdir: None,
    };

    if args.dry_run {
        let plan = compose::plan(ws, &cat, flow, &base)?;
        return exec::dry_run(ws, &plan);
    }

    let wants_report = args.json || args.report.is_some() || args.markdown.is_some();
    let x = ExecOptions {
        each: args.each,
        jobs: args.jobs,
        retries: args.retries,
        fallback: args.fallback,
        timeout: args.timeout.map(Duration::from_secs),
        check: args.check,
        // Reports need the agents' output and usage, so capture it.
        capture: wants_report || args.jobs > 1,
        quiet: args.json,
        ..ExecOptions::default()
    };
    let report = exec::run(ws, &cat, flow, &base, &x)?;

    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        report.print_summary();
    }
    if let Some(path) = &args.report {
        write_file(path, &(serde_json::to_string_pretty(&report)? + "\n"))?;
    }
    if let Some(path) = &args.markdown {
        append_file(path, &report.markdown())?;
    }
    if !report.ok {
        bail!(
            "{} of {} runs failed",
            report.totals.failed,
            report.totals.units
        );
    }
    Ok(())
}

/// `auto compare`.
#[allow(clippy::too_many_arguments)]
pub fn compare(
    ws: &Workspace,
    flow: &str,
    opts: CompareOptions,
    json: bool,
    report: Option<&Path>,
    markdown: Option<&Path>,
) -> Result<()> {
    let cat = Catalog::load(ws);
    let flow = cat.require_flow(flow)?;
    let cmp = compare::compare(ws, &cat, flow, &opts)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&cmp)?);
    } else {
        cmp.print();
    }
    if let Some(path) = report {
        write_file(path, &(serde_json::to_string_pretty(&cmp)? + "\n"))?;
    }
    if let Some(path) = markdown {
        append_file(path, &cmp.markdown())?;
    }
    Ok(())
}

/// `auto export`.
pub fn export(ws: &Workspace, flows: &[String], opts: ExportOptions, json: bool) -> Result<()> {
    let written = export::export(ws, flows, &opts)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&written)?);
    } else {
        export::print(&written, opts.dry_run);
        if !opts.dry_run {
            println!(
                "\n  {} your flows now also work inside the agents — e.g. {} in Claude Code, {} in Gemini CLI.",
                term::green("✓"),
                term::gold("/<flow> <file>"),
                term::gold("/<flow> <file>")
            );
        }
    }
    Ok(())
}

/// `auto teach`: install the flow-authoring skill into the agents.
pub fn teach(ws: &Workspace, opts: ExportOptions) -> Result<()> {
    let (description, body) = authoring::teach_skill(ws);
    let written = export::install_skill(ws, authoring::SKILL_NAME, &description, &body, &opts)?;
    export::print(&written, false);
    println!(
        "\n  {} Now ask your agent, for example: {}",
        term::green("✓"),
        term::gold("\"make an auto flow that turns meeting notes into action items\"")
    );
    Ok(())
}

/// `auto new <name>`.
pub fn new_flow(ws: &Workspace, name: &str) -> Result<()> {
    for path in authoring::new_template(ws, name)? {
        term::success(&format!("created {}", path.display()));
    }
    println!(
        "\n  Fill in the prompt, then try {}",
        term::gold(&format!("auto {name} --path <file> --dry-run"))
    );
    Ok(())
}

/// `auto create "<description>"`: the agent drafts, the user approves.
pub fn create(
    ws: &Workspace,
    description: &str,
    name: Option<&str>,
    brand: Option<&str>,
    yes: bool,
) -> Result<()> {
    let brand = brand.map_or_else(|| ws.config.default_brand.clone(), str::to_string);
    crate::commands::check_brand(ws, Some(&brand))?;
    let interactive = io::stdin().is_terminal();
    let mut feedback: Option<String> = None;
    let mut previous: Option<Proposal> = None;
    loop {
        eprintln!(
            "{} asking {} to draft the flow… (read-only, nothing is written yet)",
            term::gold("◆"),
            brand
        );
        let proposal = authoring::draft(
            ws,
            &brand,
            description,
            name,
            previous.as_ref().zip(feedback.as_deref()),
        )?;
        show_proposal(ws, &proposal);
        let issues = authoring::problems(ws, &proposal);
        for i in &issues {
            term::warn(i);
        }
        if yes {
            if !issues.is_empty() {
                bail!("the proposal has problems; run without --yes to revise it");
            }
            return save(ws, &proposal);
        }
        if !interactive {
            bail!("approval needed — run in a terminal, or pass --yes to save without asking");
        }
        let choice = ask(if issues.is_empty() {
            "Save it? [y]es · [r]evise · [n]o"
        } else {
            "[r]evise · [n]o"
        })?;
        match choice.as_str() {
            "y" | "yes" if issues.is_empty() => return save(ws, &proposal),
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

fn save(ws: &Workspace, proposal: &Proposal) -> Result<()> {
    for path in authoring::save(ws, proposal)? {
        term::success(&format!("created {}", path.display()));
    }
    println!(
        "\n  Run it: {}   ·   preview: {}",
        term::gold(&format!("auto {} --path <file>", proposal.flow.name)),
        term::gold(&format!(
            "auto {} --dry-run --path <file>",
            proposal.flow.name
        ))
    );
    Ok(())
}

/// Print a proposal the way the user reviews it.
fn show_proposal(ws: &Workspace, p: &Proposal) {
    println!(
        "\n{} {}  {}",
        term::gold("◆"),
        term::gold(&p.flow.name),
        term::muted(&p.flow.description)
    );
    if !p.notes.trim().is_empty() {
        println!("\n  {}", p.notes.trim());
    }
    for (path, content) in authoring::preview(ws, p) {
        term::section(
            &format!("new file · {}", path.display()),
            content.trim_end(),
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
                .map(|s| s.as_str())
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
    print!("\n{} {question} ", term::gold("?"));
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    Ok(answer.trim().to_lowercase())
}

fn write_file(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, text).with_context(|| format!("writing {}", path.display()))
}

fn append_file(path: &Path, text: &str) -> Result<()> {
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
