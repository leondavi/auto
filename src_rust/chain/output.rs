//! What a chain prints (terminal), and its report (`--json`, `--report`,
//! `--markdown`).

use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result};
use serde::Serialize;

use super::check::Ahead;
use super::{arrow, Chain, Start};
use crate::catalog::Flow;
use crate::cli::FlowArgs;
use crate::config::Workspace;
use crate::exec::{self, report::Report};
use crate::history::ChainLink;
use crate::term;
use crate::usage::Usage;

/// The outcome of a chain run, shaped like a flow report (`ok`, `totals`)
/// so tools that read one can read the other.
#[derive(Debug, Serialize)]
pub struct ChainReport {
    pub kind: &'static str,
    pub chain: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// The chain's id in the run history; the same as `chain_id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chain_id: Option<String>,
    /// `"done"` or `"error"`, as in a flow's report.
    pub status: &'static str,
    pub ok: bool,
    /// The link that broke (1-based), and why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub broken_at: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The command that continues from the broken link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resumed_from: Option<String>,
    pub duration_ms: u64,
    pub totals: Totals,
    pub links: Vec<LinkReport>,
    /// Notes added while it ran (`auto note`), with where they went.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub live_notes: Vec<crate::notes::Note>,
}

#[derive(Debug, Serialize)]
pub struct Totals {
    /// Links in the chain.
    pub units: usize,
    pub ok: usize,
    pub failed: usize,
    /// Tool calls refused across the links that ran in this run.
    #[serde(skip_serializing_if = "crate::exec::report::is_zero")]
    pub refused: usize,
    /// Units (across those links) with a refused tool call.
    #[serde(skip_serializing_if = "crate::exec::report::is_zero")]
    pub refused_units: usize,
    #[serde(skip_serializing_if = "Usage::is_empty")]
    pub usage: Usage,
    /// `usage.cost_usd` leaves out steps whose agent reported no cost.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cost_partial: bool,
    /// Those agents, for the summary.
    #[serde(skip)]
    pub uncosted: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct LinkReport {
    #[serde(flatten)]
    pub link: ChainLink,
    /// The link's flow run, when it ran in this run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
}

#[allow(clippy::too_many_arguments)]
pub fn report(
    chain: &Chain,
    chain_id: Option<String>,
    start: &Start,
    broken_at: Option<usize>,
    links: Vec<ChainLink>,
    reports: Vec<Option<Report>>,
    started: Instant,
    usage: Usage,
    tags: &[String],
) -> ChainReport {
    let ok_links = links.iter().filter(|l| l.status == "ok").count();
    let failed = links
        .iter()
        .filter(|l| matches!(l.status.as_str(), "failed" | "broken"))
        .count();
    let reason = broken_at.map(|i| links[i].problems.join("; "));
    let ran = reports.iter().flatten();
    let refused = ran.clone().map(|r| r.totals.refused).sum();
    let refused_units = ran.clone().map(|r| r.totals.refused_units).sum();
    let uncosted = crate::exec::report::uncosted(ran.flat_map(|r| &r.units));
    ChainReport {
        kind: "chain",
        chain: chain.name.clone(),
        tags: tags.to_vec(),
        resume: broken_at
            .and(chain_id.as_ref())
            .map(|id| format!("auto resume {id}")),
        id: chain_id.clone(),
        chain_id,
        status: if broken_at.is_none() { "done" } else { "error" },
        ok: broken_at.is_none(),
        broken_at: broken_at.map(|i| i + 1),
        reason,
        resumed_from: start.resumed_from.clone(),
        duration_ms: started.elapsed().as_millis() as u64,
        totals: Totals {
            units: links.len(),
            ok: ok_links,
            failed,
            refused,
            refused_units,
            cost_partial: usage.cost_usd.is_some() && !uncosted.is_empty(),
            uncosted,
            usage,
        },
        links: links
            .into_iter()
            .zip(reports)
            .map(|(link, mut report)| {
                // A link's own flow report carries its run's id too.
                if let Some(r) = report.as_mut().filter(|r| r.id.is_none()) {
                    r.set_id(link.run_id.clone());
                }
                LinkReport { link, report }
            })
            .collect(),
        live_notes: Vec::new(),
    }
}

/// Terminal output of a chain run (silent with `--json`).
pub struct Printer {
    pub quiet: bool,
    pub links: usize,
}

impl Printer {
    pub fn header(&self, chain: &Chain, id: Option<&str>, from: usize) {
        if self.quiet {
            return;
        }
        let names = arrow(chain.links.iter().map(|l| l.flow.as_str()));
        if chain.name == names {
            eprintln!("{} {} {names}", term::accent("◆"), term::accent("chain"));
        } else {
            eprintln!(
                "{} {} {} · {names}",
                term::accent("◆"),
                term::accent("chain"),
                term::accent(&chain.name)
            );
        }
        if from > 0 {
            let reused = if from == 1 {
                "link 1 is".to_string()
            } else {
                format!("links 1–{from} are")
            };
            eprintln!(
                "  {}",
                term::muted(&format!("resuming at link {} — {reused} reused", from + 1))
            );
        }
        if let (Some(url), Some(id)) = (crate::dashboard::local_url(), id) {
            eprintln!(
                "  {}",
                term::muted(&format!("watch live: {url}#/runs/{id}"))
            );
        }
    }

    /// The link's agent continues the previous link's conversation.
    pub fn continued(&self, yes: bool) {
        if yes && !self.quiet {
            eprintln!(
                "  {}",
                term::muted("continues the previous link's conversation")
            );
        }
    }

    pub fn link(&self, i: usize, flow: &Flow, input: &[PathBuf]) {
        if self.quiet {
            return;
        }
        eprintln!(
            "\n{} link {}/{} · {}  {}",
            term::accent("◆"),
            i + 1,
            self.links,
            term::accent(&flow.name),
            term::muted(&format!("on {}", names(input)))
        );
    }

    /// `✓ passes report.md (2.3 KB) to polish · check ok · $0.12 so far`.
    pub fn handover(&self, links: &[ChainLink], i: usize, next: Option<&str>) {
        if self.quiet {
            return;
        }
        let l = &links[i];
        let files: Vec<PathBuf> = l.handover.iter().map(PathBuf::from).collect();
        let sized: Vec<String> = files
            .iter()
            .take(3)
            .map(|f| match std::fs::metadata(f) {
                Ok(m) if m.is_file() => format!("{} ({})", file_name(f), size(m.len())),
                _ => file_name(f),
            })
            .collect();
        let more = files.len().saturating_sub(3);
        let what = match (sized.is_empty(), more) {
            (true, _) => "no files".to_string(),
            (false, 0) => sized.join(", "),
            (false, n) => format!("{} +{n} more", sized.join(", ")),
        };
        let mut extra = String::new();
        if l.check_ok == Some(true) {
            extra.push_str(" · check ok");
        }
        // KAT: what the gate let through to the next link.
        if let Some(f) = l.findings.as_ref().filter(|f| f.file.is_some()) {
            extra.push_str(&format!(
                " · findings {}: {} claims, {} hypotheses ({} of {})",
                f.verdict,
                f.claims,
                f.hypotheses,
                crate::kat::gate::size(f.bytes),
                crate::kat::gate::size(f.max_bytes)
            ));
        }
        let spent = links
            .iter()
            .filter(|l| !l.reused)
            .fold(Usage::default(), |a, l| a.add(l.usage));
        if let Some(cost) = spent.cost_usd {
            extra.push_str(&format!(" · ${cost:.2} so far"));
        }
        match next {
            Some(next) => eprintln!(
                "{} passes {what} to {next}{}",
                term::green("✓"),
                term::muted(&extra)
            ),
            None => eprintln!("{} result: {what}{}", term::green("✓"), term::muted(&extra)),
        }
    }

    /// The final summary, and the report files.
    pub fn finish(&self, r: &ChainReport, args: &FlowArgs) -> Result<()> {
        if args.json {
            println!("{}", serde_json::to_string_pretty(r)?);
        } else {
            summary(r);
        }
        if let Some(path) = &args.report {
            std::fs::write(path, serde_json::to_string_pretty(r)? + "\n")
                .with_context(|| format!("writing {}", path.display()))?;
        }
        if let Some(path) = &args.markdown {
            crate::actions::append_file(path, &markdown(r))?;
        }
        Ok(())
    }
}

fn summary(r: &ChainReport) {
    let secs = r.duration_ms as f64 / 1000.0;
    let cost = r
        .totals
        .usage
        .cost_usd
        .map(|c| format!(" · ${c:.2}"))
        .unwrap_or_default();
    let cost = if r.totals.cost_partial {
        format!(
            "{cost}{}",
            crate::exec::report::partial_text(&r.totals.uncosted)
        )
    } else {
        cost
    };
    let cost = match r.totals.refused {
        0 => cost,
        n => format!(
            "{cost} · {n} tool call{} refused",
            if n == 1 { "" } else { "s" }
        ),
    };
    eprintln!();
    match r.broken_at {
        None => {
            eprintln!(
                "{} chain {} complete · {} links · {secs:.1}s{cost}",
                term::green("✓"),
                r.chain,
                r.links.len()
            );
            for (i, l) in r.links.iter().enumerate() {
                let note = if l.link.reused { "reused" } else { "ok" };
                eprintln!("  {}. {} {}", i + 1, l.link.flow, term::muted(note));
            }
        }
        Some(n) => {
            let link = &r.links[n - 1].link;
            eprintln!(
                "{} chain {} broken at link {n}/{} ({}) · {secs:.1}s{cost}",
                term::red("✗"),
                r.chain,
                r.links.len(),
                link.flow
            );
            for p in &link.problems {
                eprintln!("  {}", term::muted(p));
            }
            let skipped: Vec<&str> = r.links[n..].iter().map(|l| l.link.flow.as_str()).collect();
            if !skipped.is_empty() {
                eprintln!(
                    "  {}",
                    term::muted(&format!("not run: {}", skipped.join(", ")))
                );
            }
            if let Some(cmd) = &r.resume {
                let kept = match n {
                    1 => String::new(),
                    2 => " (link 1 is kept)".to_string(),
                    _ => format!(" (links 1–{} are kept)", n - 1),
                };
                eprintln!("\n  fix it, then continue from link {n}{kept}:");
                eprintln!("    {}", term::accent(cmd));
                let recheckable = link.status == "broken"
                    || r.links[n - 1]
                        .report
                        .as_ref()
                        .and_then(|rep| rep.units.first())
                        .is_some_and(super::resume::recheckable);
                if recheckable {
                    eprintln!("  {}", term::muted("or, if you fixed the files by hand, check them without re-running the agent:"));
                    eprintln!("    {}", term::accent(&format!("{cmd} --recheck")));
                }
            }
        }
    }
}

/// `--markdown`: a chain table, then each link's own report.
fn markdown(r: &ChainReport) -> String {
    let state = match r.broken_at {
        None => "complete".to_string(),
        Some(n) => format!("broken at link {n}"),
    };
    let mut out = format!("## Chain {} — {state}\n\n| # | Flow | Status | Hands over | Cost |\n|---|---|---|---|---|\n", r.chain);
    for (i, l) in r.links.iter().enumerate() {
        let files: Vec<String> = l
            .link
            .handover
            .iter()
            .map(|f| file_name(&PathBuf::from(f)))
            .collect();
        let cost = l
            .link
            .usage
            .cost_usd
            .map(|c| format!("${c:.2}"))
            .unwrap_or_else(|| "—".into());
        out.push_str(&format!(
            "| {} | {} | {} | {} | {cost} |\n",
            i + 1,
            l.link.flow,
            l.link.status,
            files.join(", ")
        ));
    }
    if let Some(reason) = &r.reason {
        out.push_str(&format!("\n**Why:** {reason}\n"));
    }
    out.push('\n');
    for l in &r.links {
        if let Some(rep) = &l.report {
            out.push_str(&rep.markdown());
        }
    }
    out
}

/// `--dry-run`: the links, what each receives, then the first link's prompt.
pub fn dry_run(ws: &Workspace, chain: &Chain, ahead: &Ahead, from: usize) -> Result<()> {
    println!("{} chain {}", term::accent("◆"), term::accent(&chain.name));
    for (i, link) in chain.links.iter().enumerate() {
        let Some(plan) = &ahead.plans[i] else {
            println!("  {}. {} {}", i + 1, link.flow, term::muted("(reused)"));
            continue;
        };
        let source = if i == from {
            String::new()
        } else if ahead.plans[i - 1]
            .as_ref()
            .is_some_and(|p| !p.outputs.is_empty())
        {
            format!(", from {}'s outputs", chain.links[i - 1].flow)
        } else {
            format!(", the same files as {}", chain.links[i - 1].flow)
        };
        let model = plan.steps.first().and_then(|s| s.request.model.clone());
        let agent = format!(
            "{}{}",
            plan.brand,
            model.map(|m| format!(" · {m}")).unwrap_or_default()
        );
        println!(
            "  {}. {}  {}",
            i + 1,
            term::accent(&link.flow),
            term::muted(&format!("on {}{source} · {agent}", names(&plan.targets)))
        );
        if ahead.continues[i] {
            println!(
                "     {}",
                term::muted(&format!(
                    "continues {}'s conversation",
                    chain.links[i - 1].flow
                ))
            );
        }
        if let Some(line) = exec::folders_line(plan) {
            println!("     {}", term::muted(&line));
        }
        for cmd in exec::command_lines(ws, plan)? {
            println!("     {}", term::muted(&format!("$ {cmd}")));
        }
        if let Some(cmd) = &link.check {
            println!("     {}", term::muted(&format!("handover check: {cmd}")));
        }
    }
    for w in &ahead.warnings {
        term::warn(w);
    }
    // The first link's prompt in full (later links' inputs only exist once
    // the links before them have run).
    println!();
    match ahead.plans.get(from).and_then(Option::as_ref) {
        Some(plan) => exec::dry_run(ws, plan),
        None => Ok(()),
    }
}

/// `--dry-run --json` for a chain: each link's plan as data (see
/// [`exec::dry_run_json`]). A link after a KAT producer shows where the
/// findings will go; the files a link receives are predicted, as in the
/// human view. Reused links (a resume) are `null`.
pub fn dry_run_json(
    ws: &Workspace,
    chain: &Chain,
    flows: &[&crate::catalog::Flow],
    ahead: &Ahead,
    args: &FlowArgs,
) -> Result<serde_json::Value> {
    let mut links = Vec::new();
    for (i, link) in chain.links.iter().enumerate() {
        let Some(plan) = &ahead.plans[i] else {
            links.push(serde_json::Value::Null);
            continue;
        };
        let checks = exec::checks_of(flows[i].check.as_deref(), None);
        let mut value = exec::dry_run_json(ws, plan, &checks)?;
        // The run's own --check applies after the last link only, on what
        // that link hands over (its placeholders filled in with those files).
        if let Some(check) = (i + 1 == chain.links.len())
            .then_some(args.check.as_deref())
            .flatten()
        {
            let mut handed = plan.clone();
            handed.targets = super::check::handover_of(plan);
            if let Some(first) = handed.targets.first() {
                handed
                    .vars
                    .insert("path".into(), first.display().to_string());
            }
            let rendered = exec::dry_run_json(ws, &handed, &[check.to_string()])?;
            if let (Some(list), Some(c)) = (
                value["checks"].as_array_mut(),
                rendered["checks"].get(0).cloned(),
            ) {
                list.push(c);
            }
        }
        value["handover_check"] = serde_json::json!(link.check);
        value["kat"] = serde_json::json!(super::findings::budget(chain, flows, i));
        links.push(value);
    }
    Ok(serde_json::json!({
        "kind": "dry_run_chain",
        "chain": chain.name,
        "links": links,
        "warnings": ahead.warnings,
    }))
}

fn names(files: &[PathBuf]) -> String {
    match files.len() {
        0 => "its default files".into(),
        1..=3 => files
            .iter()
            .map(|f| file_name(f))
            .collect::<Vec<_>>()
            .join(", "),
        n => format!(
            "{} +{} more",
            files
                .iter()
                .take(3)
                .map(|f| file_name(f))
                .collect::<Vec<_>>()
                .join(", "),
            n - 3
        ),
    }
}

fn file_name(f: &std::path::Path) -> String {
    f.file_name().map_or_else(
        || f.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn size(bytes: u64) -> String {
    match bytes {
        b if b < 1024 => format!("{b} B"),
        b if b < 1024 * 1024 => format!("{:.1} KB", b as f64 / 1024.0),
        b => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
    }
}
