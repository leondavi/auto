//! Chains: run flows one after another, each working on what the previous
//! one handed over, and check every handover.
//!
//! - **Define:** a flow file with `"chain": ["draft_report", "polish_docs"]`
//!   (a link may be `{"flow", "check", "vars", "brand", "model"}`), or a
//!   one-off `auto <flow> --then <flow> …`.
//! - **Handover:** link N+1 works on link N's declared `outputs`, or, if it
//!   declared none, on the same files link N worked on.
//! - **Before anything runs** (and costs money) every link is composed
//!   against the input it is predicted to receive ([`check::plan_ahead`]).
//! - **After each link** the flow must have succeeded, every handed-over
//!   file must exist and not be empty, and the link's `check` must pass
//!   ([`check::verify`]). The first failure stops the chain: it is broken
//!   at that link, later links are skipped, and `auto resume` continues
//!   from there ([`resume`]).
//! - **While building** one (the UI's chain builder), [`preview::preview`]
//!   predicts every handover the same way, with placeholders for what
//!   isn't known yet.
//! - Recording: one `kind: "chain"` record with a [`ChainLink`] per link,
//!   plus an ordinary record per link run (`parent` = the chain's id).
//!
//! The checks are structural; whether the content is *good* is what a
//! link's `check` (tests, a linter, a schema) is for.

mod check;
pub use check::snapshot_dir;
mod cost;
mod findings;
#[cfg(all(test, unix))]
mod kat_tests;
mod output;
pub mod preview;
pub mod resume;
#[cfg(all(test, unix))]
mod tests;
mod thread;

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{bail, Result};

use crate::catalog::{Catalog, Flow, LinkRef, LinkSpec};
use crate::cli::FlowArgs;
use crate::compose::{self, Plan, RunOptions};
use crate::config::Workspace;
use crate::dirspec;
use crate::exec::{self, report::Report, ExecOptions};
use crate::history::{self, ChainLink, FileStamp, Origin, Recorder, RunMeta, RunRecord};
use crate::usage::Usage;

/// A chain to run.
#[derive(Debug, Clone)]
pub struct Chain {
    pub name: String,
    pub description: String,
    pub links: Vec<LinkSpec>,
    /// The saved chain flow this run comes from (its `files`, `vars` and
    /// `max_cost` are defaults), even when `--then` added links.
    pub saved: Option<String>,
}

impl Chain {
    /// The chain a flow run describes: a chain flow (plus any `--then`), or
    /// a plain flow followed by `--then` flows. `None` for a plain run.
    pub fn from_run(flow: &Flow, then: &[String]) -> Option<Chain> {
        if !flow.is_chain() && then.is_empty() {
            return None;
        }
        let mut links: Vec<LinkSpec> = if flow.is_chain() {
            flow.chain.iter().map(LinkRef::spec).collect()
        } else {
            vec![LinkRef::Named(flow.name.clone()).spec()]
        };
        links.extend(then.iter().map(|f| LinkRef::Named(f.clone()).spec()));
        let names = arrow(links.iter().map(|l| l.flow.as_str()));
        let (name, description) = match (flow.is_chain(), then.is_empty()) {
            (true, true) => (flow.name.clone(), flow.description.clone()),
            (true, false) => (names.clone(), flow.description.clone()),
            _ => (names.clone(), format!("chain: {names}")),
        };
        Some(Chain {
            name,
            description,
            links,
            saved: flow.is_chain().then(|| flow.name.clone()),
        })
    }
}

/// A saved chain's links for listings: each link's flow (found or not),
/// its own options, and what it hands over.
pub fn links_json(flow: &Flow, cat: &Catalog) -> serde_json::Value {
    let links: Vec<serde_json::Value> = flow
        .chain
        .iter()
        .map(LinkRef::spec)
        .enumerate()
        .map(|(i, l)| {
            let target = cat.flow(&l.flow);
            let kat = l.kat.clone().or_else(|| target.and_then(|f| f.kat.clone()));
            // The last link hands findings to nobody, so it is never asked
            // for any, whatever its "kat" says.
            let last = i + 1 == flow.chain.len();
            let kat_ignored = last && kat.as_ref().is_some_and(crate::kat::KatSpec::enabled);
            serde_json::json!({
                "flow": l.flow,
                "found": target.is_some(),
                "description": target.map(|f| f.description.clone()),
                "check": l.check,
                "vars": l.vars,
                "brand": l.brand,
                "model": l.model,
                "dirs": l.dirs,
                // What the link really does: its own "kat", else its flow's.
                "kat": kat,
                "kat_ignored": kat_ignored,
                "hands_over": target.map(|f| if f.outputs.is_empty() { "its target files".to_string() } else { f.outputs.join(", ") }),
            })
        })
        .collect();
    serde_json::Value::Array(links)
}

/// Variables a chain needs: its own, plus every link's required ones that
/// neither the chain nor the link itself provides.
pub fn required_vars(flow: &Flow, cat: &Catalog) -> Vec<String> {
    let mut out: Vec<String> = flow
        .vars
        .iter()
        .filter(|v| v.required && v.default.is_none())
        .map(|v| v.name.clone())
        .collect();
    for spec in flow.chain.iter().map(LinkRef::spec) {
        let Some(f) = cat.flow(&spec.flow) else {
            continue;
        };
        for v in &f.vars {
            let given = spec.vars.contains_key(&v.name)
                || flow
                    .vars
                    .iter()
                    .any(|c| c.name == v.name && c.default.is_some());
            if v.required && v.default.is_none() && !given && !out.contains(&v.name) {
                out.push(v.name.clone());
            }
        }
    }
    out
}

/// `a → b → c`.
pub fn arrow<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names.collect::<Vec<_>>().join(" → ")
}

/// Where a chain run starts: link 0 for a new run, later for a resume.
#[derive(Debug, Default)]
pub struct Start {
    pub index: usize,
    /// The files the first link to run receives (`None`: `--path`).
    pub input: Option<Vec<PathBuf>>,
    /// Links before `index`, carried over from the earlier run.
    pub reused: Vec<ChainLink>,
    pub resumed_from: Option<String>,
    pub root: Option<String>,
    /// Re-verify link `index`'s handover without running its agent.
    pub recheck: bool,
    /// With `recheck`: the findings link `index` produced in the earlier
    /// run. A link that broke on its own check (an approval gate, say) still
    /// made them, and they travel on once the check passes.
    pub rechecked_findings: Option<crate::kat::KatRecord>,
}

/// `auto <chain>` / `auto <flow> --then …`.
pub fn run(
    ws: &Workspace,
    cat: &Catalog,
    chain: Chain,
    mut args: FlowArgs,
    origin: Origin,
) -> Result<()> {
    saved_defaults(cat, &chain, &mut args)?;
    let outcome = execute(ws, cat, &chain, &args, origin, Start::default())?;
    outcome.result()
}

/// A saved chain's own `files`, `vars`, `dirs` and `max_cost` are the
/// defaults of a run of it (used by [`run`], and by the UI's check before
/// a run).
pub fn saved_defaults(cat: &Catalog, chain: &Chain, args: &mut FlowArgs) -> Result<()> {
    if let Some(saved) = chain
        .saved
        .as_deref()
        .and_then(|n| cat.flow(n))
        .filter(|f| f.is_chain())
    {
        args.max_cost = args.max_cost.or(saved.max_cost);
        // The chain's own folders go to every link (recorded, so a resume
        // keeps them).
        for d in &saved.dirs {
            let list = if d.read_only {
                &mut args.read_dirs
            } else {
                &mut args.dirs
            };
            if !list.contains(&d.path) {
                list.push(d.path.clone());
            }
        }
        if args.paths.is_empty() {
            args.paths = saved.files.clone();
        }
        if let Some(name) = var_defaults(saved, args) {
            bail!("{} needs --var {name}=…", chain.name);
        }
    }
    Ok(())
}

/// A saved chain's variable defaults, for every link: filled in like a
/// flow's own defaults (`{{cwd}}/report.md`), where a `--var` is taken as
/// written, and recorded apart from `--var`s so a resume does the same.
/// Returns a required variable that has no value.
fn var_defaults(saved: &Flow, args: &mut FlowArgs) -> Option<String> {
    let mut missing = None;
    for v in &saved.vars {
        if args.vars.iter().any(|(k, _)| *k == v.name)
            || args.var_defaults.iter().any(|d| d.name == v.name)
        {
            continue;
        }
        match &v.default {
            Some(d) => args.var_defaults.push(compose::VarDefault {
                name: v.name.clone(),
                value: d.clone(),
                path: v.path,
            }),
            None if v.required => missing = missing.or_else(|| Some(v.name.clone())),
            None => {}
        }
    }
    missing
}

/// Can `chain` run from link `index` with `input` (`None`: `--path`, as
/// [`execute`] takes it)? Checked before a resume touches any file (no
/// agent runs, nothing is written).
pub fn preflight(
    ws: &Workspace,
    cat: &Catalog,
    chain: &Chain,
    args: &FlowArgs,
    index: usize,
    input: Option<&[PathBuf]>,
) -> Result<()> {
    let flows = check::flows(cat, chain)?;
    let first: Vec<String> = match input {
        Some(files) => files.iter().map(|p| p.display().to_string()).collect(),
        None => args.paths.clone(),
    };
    check::plan_ahead(ws, cat, chain, &flows, args, index, &first, input.is_some())?;
    // What `execute` would refuse anyway, refused before a resume restores
    // any file.
    if args.per_unit() {
        bail!("--each and --batch aren't supported for chains yet — run the chain once per file instead");
    }
    cost::Costs::new(args, &flows)?;
    if !args.dry_run {
        exec::check_depth()?;
    }
    Ok(())
}

/// What a new run of `chain` checks before any link runs (every link
/// exists and composes against the input it will receive): nothing runs,
/// nothing is written. The UI asks before it steps aside for the run.
pub fn check_new_run(
    ws: &Workspace,
    cat: &Catalog,
    chain: &Chain,
    args: &FlowArgs,
) -> Result<Vec<String>> {
    let flows = check::flows(cat, chain)?;
    let ahead = check::plan_ahead(ws, cat, chain, &flows, args, 0, &args.paths, false)?;
    Ok(ahead.warnings)
}

/// The end of a chain run.
#[derive(Debug)]
pub struct Outcome {
    pub id: Option<String>,
    pub ok: bool,
    pub error: Option<String>,
    /// Where it broke, without the reason (`broken at link 2 of 3 (fix)`):
    /// what the command's own error says, since the summary printed just
    /// before already gave the reason.
    pub headline: Option<String>,
}

impl Outcome {
    pub fn result(self) -> Result<()> {
        match (self.headline, self.error) {
            _ if self.ok => Ok(()),
            (Some(h), _) => bail!("chain {h}"),
            (None, Some(e)) => bail!("chain {e}"),
            (None, None) => Ok(()),
        }
    }
}

/// Run (or, with `--dry-run`, preview) `chain` from `start`.
pub fn execute(
    ws: &Workspace,
    cat: &Catalog,
    chain: &Chain,
    args: &FlowArgs,
    origin: Origin,
    start: Start,
) -> Result<Outcome> {
    if args.per_unit() {
        bail!("--each and --batch aren't supported for chains yet — run the chain once per file instead");
    }
    let flows = check::flows(cat, chain)?;
    let first_input: Vec<String> = match &start.input {
        Some(files) => files.iter().map(|f| f.display().to_string()).collect(),
        None => args.paths.clone(),
    };
    let ahead = check::plan_ahead(
        ws,
        cat,
        chain,
        &flows,
        args,
        start.index,
        &first_input,
        start.input.is_some(),
    )?;
    if args.dry_run {
        if args.json {
            let value = output::dry_run_json(ws, chain, &flows, &ahead, args)?;
            println!("{}", serde_json::to_string_pretty(&value)?);
        } else {
            output::dry_run(ws, chain, &ahead, start.index)?;
        }
        return Ok(Outcome {
            id: None,
            ok: true,
            error: None,
            headline: None,
        });
    }
    for w in &ahead.warnings {
        if !args.json {
            crate::term::warn(w);
        }
    }
    exec::check_depth()?;
    // The chain's cap (what *this* run spends), and each link's own.
    let costs = cost::Costs::new(args, &flows)?;

    let started = Instant::now();
    let mut links: Vec<ChainLink> = chain
        .links
        .iter()
        .enumerate()
        .map(
            |(i, spec)| match start.reused.get(i).filter(|_| i < start.index) {
                Some(prev) => ChainLink {
                    reused: true,
                    usage: Usage::default(),
                    duration_ms: 0,
                    status: "ok".into(),
                    ..prev.clone()
                },
                None => ChainLink {
                    flow: spec.flow.clone(),
                    vars: spec.vars.clone(),
                    brand: spec.brand.clone(),
                    model: spec.model.clone(),
                    dirs: spec.dirs.clone(),
                    check: spec.check.clone(),
                    kat: spec.kat.clone(),
                    session: spec.session,
                    status: "pending".into(),
                    ..ChainLink::default()
                },
            },
        )
        .collect();
    let recorder = Recorder::start(
        &ws.home,
        RunRecord {
            kind: "chain".into(),
            flow: chain.name.clone(),
            description: chain.description.clone(),
            source: history::source_label(origin, |k| std::env::var(k).ok()).into(),
            tags: history::run_tags(&args.tags),
            cwd: cwd(),
            meta: RunMeta {
                saved_chain: chain.saved.clone(),
                var_defaults: args.var_defaults.clone(),
                ..run_meta(args, &args.paths, &args.vars)
            },
            units_total: links.len(),
            chain: links.clone(),
            resumed_from: start.resumed_from.clone(),
            root: start.root.clone(),
            ..RunRecord::default()
        },
    );
    let chain_id = recorder.as_ref().map(Recorder::id);
    // The chain takes live notes for its links (unless its flow says no).
    if let Some(id) = &chain_id {
        let refused = chain
            .saved
            .as_deref()
            .and_then(|n| cat.flow(n))
            .and_then(crate::notes::deliver::refusal);
        crate::notes::deliver::open_run(&history::runs_dir(&ws.home), id, refused);
    }
    // Mark the earlier run as resumed right away: if this one is killed, the
    // earlier run must not look unfinished (and be resumed twice).
    if let (Some(from), Some(id)) = (&start.resumed_from, &chain_id) {
        history::annotate(&ws.home, from, |r| r.resumed_by = Some(id.clone()));
    }
    let out = output::Printer {
        quiet: args.json,
        links: links.len(),
    };
    out.header(chain, chain_id.as_deref(), start.index);

    let mut paths = first_input;
    let mut broken_at = None;
    let mut reports: Vec<Option<Report>> = vec![None; links.len()];
    // A resume's reused links keep the copies of what they handed over in
    // this run's own history folder, so a later resume of this run can still
    // restore them after the earlier run is pruned.
    if let Some(id) = chain_id.as_deref() {
        for (i, link) in links.iter_mut().enumerate().take(start.index) {
            if let Some(copy) = link
                .snapshot
                .as_deref()
                .and_then(|from| check::carry_snapshot(&ws.home, id, i, Path::new(from)))
            {
                link.snapshot = Some(copy);
            }
        }
    }
    // KAT, hand over hand: the last accepted packet stays held while the
    // next link prepares its own (a resume picks up the held one).
    let mut held = findings::resumed(&mut links, start.index, &ws.home, chain_id.as_deref());
    let mut thread: Option<thread::Thread> = None;
    for i in start.index..links.len() {
        let flow = flows[i];
        let spec = &chain.links[i];
        let mut base = link_options(
            args,
            spec,
            &paths,
            i,
            i > start.index || start.input.is_some(),
        );
        // `--note` goes to the first link that runs: link 1, or where a
        // resume starts (its note is the one added for the resume).
        base.note = (i == start.index).then(|| args.note.clone()).flatten();
        base.chain_tools = compose::chain_tools(&flows, &link_brands(ws, args, chain, &flows));
        if let Some(warning) = findings::prepare(&mut base, chain, &flows, i, &held) {
            if !args.json {
                crate::term::warn(&warning);
            }
        }
        links[i].status = "running".into();
        sync(&recorder, &links);
        let link_started = Instant::now();
        let link_started_at = std::time::SystemTime::now();
        let link_budget = costs.for_link(i);
        let ctx = LinkRun {
            budget: link_budget.clone(),
            ws,
            cat,
            args,
            origin,
            chain_id: chain_id.as_deref(),
            chain_recorder: recorder.as_ref(),
            index: i,
            kat_budget: findings::budget(chain, &flows, i),
            continues: spec.session == Some(crate::catalog::flow::LinkSession::Continue),
            thread: thread.as_ref(),
            foreseen: !(ahead.continues[i] || (i == start.index && i > 0)),
        };
        let recheck = start.recheck && i == start.index;
        let outcome = if recheck {
            ctx.recheck(flow, &base)
        } else {
            ctx.run(flow, &base, &out)
        };
        links[i].run_id = outcome.run_id.clone();
        links[i].inputs = outcome
            .inputs
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        links[i].changed = outcome.changed;
        links[i].continued = outcome.continued;
        // The conversation the next link may continue.
        thread = match (&outcome.plan, &outcome.report) {
            (Some(plan), Some(report)) => thread::of(plan, report),
            _ => None,
        };
        links[i].untouched = outcome.touched == Some(false);
        held.ran(i, outcome.touched);
        links[i].duration_ms = link_started.elapsed().as_millis() as u64;
        links[i].usage = outcome
            .report
            .as_ref()
            .map(|r| r.totals.usage)
            .unwrap_or_default();
        costs.spent(link_budget.as_ref(), &links[i].usage);

        let next = flows.get(i + 1).copied();
        // The chain's `--check` is its final gate: on what the last link
        // hands over, like a link's own `check` (and a recheck).
        let final_check = (i + 1 == links.len())
            .then_some(args.check.as_deref())
            .flatten();
        let checks: Vec<&str> = spec
            .check
            .as_deref()
            .into_iter()
            .chain(final_check.filter(|c| Some(*c) != spec.check.as_deref()))
            .collect();
        let mut verdict = check::verify(flow, &outcome, &checks, next, args.timeout);
        // Re-checked by hand: the link's flow also owes its own `check`,
        // judged as in a normal run (on the link's own inputs).
        if let (true, Some(cmd), Some(plan)) = (recheck, flow.check.as_deref(), &outcome.plan) {
            if verdict.problems.is_empty() {
                let c = exec::flow_check(cmd, plan, args.timeout);
                if !c.ok {
                    // No agent ran: the files were refused, as by a link's
                    // own check (and can be re-checked again).
                    verdict.status = "broken";
                    verdict.problems.push(format!(
                        "{} failed: check `{}` failed{}",
                        flow.name,
                        c.command,
                        c.output
                            .lines()
                            .rev()
                            .map(str::trim)
                            .find(|l| !l.is_empty())
                            .map(|l| format!(": {l}"))
                            .unwrap_or_default()
                    ));
                }
            }
        }
        // KAT: a producing link's findings must pass the gate before they
        // travel; refused or missing ones break the chain here, like a
        // missing output file. When the link already failed (its findings
        // were refused on every attempt), the refusal is still recorded,
        // with the agent's block kept, so it can be looked at.
        let failed_before = !verdict.problems.is_empty();
        // Re-checked by hand: its agent didn't run again, so the findings
        // are the ones it made last time (kept when its check broke the
        // chain), not a missing block.
        let carried = recheck
            .then(|| start.rechecked_findings.clone())
            .flatten()
            .filter(findings::deliverable)
            .map(|rec| findings::carry(rec, &ws.home, chain_id.as_deref(), i));
        if carried.is_some() {
            links[i].findings = carried.clone();
        }
        if let (Some(max_bytes), false) = (
            findings::budget(chain, &flows, i),
            failed_before && outcome.report.is_none(),
        ) {
            let producer = findings::Producer {
                home: &ws.home,
                chain_id: chain_id.as_deref(),
                index: i,
                max_bytes,
                started: link_started_at,
                // Re-checked: no deliverable packet came over, so the block
                // the earlier run kept is gated again (or the link fails).
                earlier: recheck
                    .then_some(start.resumed_from.as_deref())
                    .flatten()
                    .map(|from| (from, start.rechecked_findings.as_ref())),
            };
            let record = carried.unwrap_or_else(|| findings::collect(&producer, &outcome));
            if failed_before {
                let because = verdict
                    .problems
                    .iter()
                    .any(|p| p.contains(crate::exec::FINDINGS_REFUSED));
                // Refused findings are why it failed: kept to look at. Good
                // findings from a link that failed its check (a gate waiting
                // for a person) are kept for `auto resume --recheck`; they
                // don't travel while the chain is broken.
                if (because && record.verdict == "refused")
                    || (!because && findings::deliverable(&record))
                {
                    links[i].findings = Some(record);
                }
            } else {
                if record.claims_dropped > 0 && !args.json {
                    crate::term::warn(&format!(
                        "link {}'s findings lost {} of {} claims to the {} budget — the next link gets the first {} and can read the rest in {}; raise \"max_bytes\" to keep them",
                        i + 1,
                        record.claims_dropped,
                        record.claims + record.claims_dropped,
                        crate::kat::gate::size(record.max_bytes),
                        record.claims,
                        record
                            .file
                            .as_deref()
                            .map(|f| Path::new(f).with_file_name(findings::WHOLE_FILE).display().to_string())
                            .unwrap_or_else(|| "the whole packet".into())
                    ));
                }
                match (record.verdict.as_str(), &record.file) {
                    ("accepted" | "trimmed", Some(file)) => held.step(crate::kat::Held {
                        link: i,
                        file: PathBuf::from(file),
                    }),
                    ("refused", _) => {
                        verdict.status = "broken";
                        verdict.problems.push(format!(
                            "{} {}",
                            crate::exec::FINDINGS_REFUSED,
                            record
                                .notes
                                .first()
                                .map_or("no reason given", String::as_str)
                        ));
                    }
                    _ => {}
                }
                links[i].findings = Some(record);
            }
        }
        links[i].handover = verdict
            .files
            .iter()
            .map(|f| f.display().to_string())
            .collect();
        links[i].problems = verdict.problems.clone();
        links[i].check_ok = verdict.check_ok;
        links[i].status = verdict.status.into();
        if verdict.problems.is_empty() {
            links[i].stamps = verdict
                .files
                .iter()
                .filter_map(|f| FileStamp::of(f))
                .collect();
            links[i].snapshot = chain_id
                .as_deref()
                .and_then(|id| check::snapshot(&ws.home, id, i, &verdict.files));
        }
        reports[i] = outcome.report;
        sync(&recorder, &links);
        if !verdict.problems.is_empty() {
            broken_at = Some(i);
            for later in &mut links[i + 1..] {
                later.status = "skipped".into();
            }
            break;
        }
        out.handover(&links, i, next.map(|n| n.name.as_str()));
        paths = links[i].handover.clone();
    }

    let ok = broken_at.is_none();
    let usage = total_usage(&links);
    let headline = broken_at.map(|i| {
        format!(
            "broken at link {} of {} ({})",
            i + 1,
            links.len(),
            links[i].flow
        )
    });
    let error = broken_at
        .zip(headline.as_ref())
        .map(|(i, h)| format!("{h}: {}", links[i].problems.join("; ")));
    if let Some(rec) = &recorder {
        let final_links = links.clone();
        rec.edit(|r| {
            set_progress(r, final_links);
            r.usage = usage;
        });
        rec.complete(ok, error.clone(), None);
    }
    let tags = history::run_tags(&args.tags);
    let mut report = output::report(
        chain,
        chain_id.clone(),
        &start,
        broken_at,
        links,
        reports,
        started,
        usage,
        &tags,
    );
    report.live_notes = recorder
        .as_ref()
        .map(Recorder::live_notes)
        .unwrap_or_default();
    out.finish(&report, args)?;
    Ok(Outcome {
        id: chain_id,
        ok,
        error,
        // With --json nothing was printed: the error keeps the reason.
        headline: headline.filter(|_| !args.json),
    })
}

/// The run options of link `i`: its input files, the chain's options, and
/// the link's own `vars`/`brand`/`model`. `--note` goes to the first link;
/// `--check` is the chain's final gate, so only the last link runs it.
fn link_options(
    args: &FlowArgs,
    spec: &LinkSpec,
    paths: &[String],
    i: usize,
    literal_input: bool,
) -> RunOptions {
    // `--var` values are used as written; the link's own `vars` (they win
    // over `--var`) and the chain's defaults are filled in like the flow's
    // own defaults, so `{{cwd}}` or `{{path}}` there works for this link.
    let vars: Vec<(String, String)> = args
        .vars
        .iter()
        .filter(|(k, _)| !spec.vars.contains_key(k))
        .cloned()
        .collect();
    let mut defaults: Vec<compose::VarDefault> = args
        .var_defaults
        .iter()
        .filter(|d| !spec.vars.contains_key(&d.name) && !vars.iter().any(|(k, _)| *k == d.name))
        .cloned()
        .collect();
    defaults.extend(spec.vars.iter().map(|(k, v)| {
        compose::VarDefault {
            name: k.clone(),
            value: v.clone(),
            // The chain's own declaration of the name, if any.
            path: args
                .var_defaults
                .iter()
                .find(|d| d.name == *k)
                .and_then(|d| d.path),
        }
    }));
    RunOptions {
        session: None,
        paths: paths.to_vec(),
        // Handed-over files (and a resume's inputs) are exact paths.
        literal: i > 0 || literal_input,
        vars,
        defaults,
        brand: args.brand.clone().or_else(|| spec.brand.clone()),
        model: args.model.clone().or_else(|| spec.model.clone()),
        autonomy: args.autonomy,
        note: if i == 0 { args.note.clone() } else { None },
        passthrough: args.passthrough.clone(),
        // The chain's folders (`--dir`, `--read-dir`, its own `dirs`), plus
        // this link's.
        dirs: {
            let mut dirs = dirspec::from_flags(&args.dirs, &args.read_dirs);
            for d in &spec.dirs {
                dirspec::merge(&mut dirs, d);
            }
            dirs
        },
        workdir: None,
        // Set per link by `findings` (a packet for this link, or the
        // instructions to make one).
        kat_produce: None,
        kat_findings: None,
        chain_tools: None,
        max_cost: args.max_cost,
        continues: None,
    }
}

/// Everything one link's run needs besides the flow.
struct LinkRun<'a> {
    budget: Option<std::sync::Arc<exec::budget::Budget>>,
    ws: &'a Workspace,
    cat: &'a Catalog,
    args: &'a FlowArgs,
    origin: Origin,
    chain_id: Option<&'a str>,
    /// The chain's own record, told what the link received before its
    /// agent starts.
    chain_recorder: Option<&'a Recorder>,
    index: usize,
    /// KAT: this link hands findings on, with this byte budget.
    kat_budget: Option<usize>,
    /// The link asks to continue the previous link's conversation
    /// (`"session": "continue"`), and that conversation, if it left one.
    continues: bool,
    thread: Option<&'a thread::Thread>,
    /// The checks before the chain started already said why it can't.
    foreseen: bool,
}

/// What running one link produced.
pub(crate) struct LinkOutcome {
    plan: Option<Plan>,
    report: Option<Report>,
    run_id: Option<String>,
    inputs: Vec<PathBuf>,
    changed: Option<bool>,
    /// Whether the link changed anything at all (`changed`, or anything else
    /// in its work folder's git tree): KAT findings travel on only past a
    /// link known to have changed nothing.
    touched: Option<bool>,
    /// The target files whose content the link changed (compared before
    /// and after), e.g. to tell what it wrote itself.
    changed_files: Vec<PathBuf>,
    /// The link could not even start.
    error: Option<String>,
    /// Re-verified without running (`auto resume --recheck`).
    rechecked: bool,
    /// Its agent continued the previous link's conversation.
    continued: bool,
}

impl LinkRun<'_> {
    fn compose(&self, flow: &Flow, base: &RunOptions) -> Result<Plan, Box<LinkOutcome>> {
        compose::plan(self.ws, self.cat, flow, base).map_err(|e| {
            Box::new(LinkOutcome {
                plan: None,
                report: None,
                run_id: None,
                inputs: vec![],
                changed: None,
                touched: None,
                changed_files: vec![],
                error: Some(format!("{e:#}")),
                rechecked: false,
                continued: false,
            })
        })
    }

    /// Run one link as an ordinary, recorded flow run.
    fn run(&self, flow: &Flow, base: &RunOptions, out: &output::Printer) -> LinkOutcome {
        let mut plan = match self.compose(flow, base) {
            Ok(plan) => plan,
            Err(failed) => return *failed,
        };
        let args = self.args;
        // `"session": "continue"`: into the previous link's conversation,
        // when it left one this link can use; else a new one, said why.
        let mut conversation = None;
        let continuing;
        let base = match self.continue_into(&plan) {
            Ok(Some(t)) => {
                continuing = RunOptions {
                    continues: Some(t.shape.system.clone()),
                    ..base.clone()
                };
                plan = match self.compose(flow, &continuing) {
                    Ok(plan) => plan,
                    Err(failed) => return *failed,
                };
                conversation = Some(((t.brand.clone(), t.id.clone()), t.cost));
                &continuing
            }
            Ok(None) => base,
            Err(why) => {
                if !args.json && !self.foreseen {
                    crate::term::warn(&format!(
                        "link {} starts a new conversation instead of continuing the previous link's: {why}",
                        self.index + 1
                    ));
                }
                base
            }
        };
        let continued = conversation.is_some();
        out.link(self.index, flow, &plan.targets);
        out.continued(continued);
        let x = ExecOptions {
            conversation,
            jobs: 1,
            retries: args.retries,
            fallback: args.fallback.clone(),
            timeout: args.timeout.map(std::time::Duration::from_secs),
            // The chain's `--check` runs on what the last link hands over,
            // after it (see `execute`), not on what it received.
            check: None,
            capture: args.json || args.report.is_some() || args.markdown.is_some(),
            quiet: args.json,
            budget: self.budget.clone(),
            // A producing link's packet is gated inside each attempt, so a
            // missing or refused packet is retried (with the reason) like a
            // failing check.
            reply_gate: self
                .kat_budget
                .map(|max_bytes| findings::reply_gate(&plan, max_bytes)),
            ..ExecOptions::default()
        };
        let recorder = Recorder::start(
            &self.ws.home,
            RunRecord {
                flow: flow.name.clone(),
                description: flow.description.clone(),
                source: history::source_label(self.origin, |k| std::env::var(k).ok()).into(),
                tags: history::run_tags(&args.tags),
                cwd: cwd(),
                // The `--var`s, plus the link's and the chain's defaults
                // as this link filled them in.
                meta: run_meta(
                    args,
                    &base.paths,
                    &base
                        .vars
                        .iter()
                        .chain(
                            plan.user_vars
                                .iter()
                                .filter(|(k, _)| base.defaults.iter().any(|d| d.name == *k)),
                        )
                        .cloned()
                        .collect::<Vec<_>>(),
                ),
                parent: self.chain_id.map(String::from),
                link: Some(self.index),
                ..RunRecord::default()
            },
        );
        let run_id = recorder.as_ref().map(Recorder::id);
        // On the chain's record before the agent starts: a chain killed
        // during this link resumes on exactly what the link received.
        if let Some(chain) = self.chain_recorder {
            let (i, id) = (self.index, run_id.clone());
            let inputs: Vec<String> = plan
                .targets
                .iter()
                .map(|p| p.display().to_string())
                .collect();
            chain.edit(move |r| {
                if let Some(link) = r.chain.get_mut(i) {
                    link.inputs = inputs;
                    link.run_id = id;
                }
            });
        }
        let observer: &dyn exec::Observer = match &recorder {
            Some(r) => r,
            None => &exec::NoObserver,
        };
        // Content before and after, file by file (a folder target by the
        // files in it), so KAT knows exactly which files this link wrote.
        let before = crate::tree::fingerprint(&plan.targets);
        let tree_before = tree_state(self.ws, &plan);
        let result = exec::run_observed(self.ws, self.cat, flow, base, &x, observer);
        let after = crate::tree::fingerprint(&plan.targets);
        let changed_files = crate::tree::changed(&before, &after);
        let changed = Some(!changed_files.is_empty());
        let touched = touched(
            &plan,
            !changed_files.is_empty(),
            tree_before,
            tree_state(self.ws, &plan),
        );
        let inputs = plan.targets.clone();
        match result {
            Ok(report) => {
                if let Some(rec) = &recorder {
                    rec.finish(&report);
                }
                if !args.json {
                    report.print_summary();
                }
                LinkOutcome {
                    plan: Some(plan),
                    report: Some(report),
                    run_id,
                    inputs,
                    changed,
                    touched,
                    changed_files: changed_files.clone(),
                    error: None,
                    rechecked: false,
                    continued,
                }
            }
            Err(e) => {
                if let Some(rec) = &recorder {
                    rec.fail(&format!("{e:#}"));
                }
                LinkOutcome {
                    plan: Some(plan),
                    report: None,
                    run_id,
                    inputs,
                    changed,
                    touched,
                    changed_files: changed_files.clone(),
                    error: Some(format!("{e:#}")),
                    rechecked: false,
                    continued,
                }
            }
        }
    }

    /// The conversation this link continues: `Ok(None)` when it doesn't
    /// ask to, `Err` when it asks but can't.
    fn continue_into(&self, plan: &Plan) -> Result<Option<&thread::Thread>, String> {
        if !self.continues {
            return Ok(None);
        }
        let t = self.thread.ok_or_else(|| {
            if self.index == 0 {
                "it is the first link".to_string()
            } else {
                "the previous link left no conversation to continue (it didn't run in this run, \
                 or its agent's CLI didn't finish its turn)"
                    .to_string()
            }
        })?;
        let next = thread::Shape::first(plan).ok_or_else(|| "it has no step".to_string())?;
        match thread::gap(self.ws, &t.shape, &next) {
            Some(why) => Err(why),
            None => Ok(Some(t)),
        }
    }

    /// `auto resume --recheck`: the files were fixed by hand — re-verify
    /// this link's handover without running its agent again.
    fn recheck(&self, flow: &Flow, base: &RunOptions) -> LinkOutcome {
        match self.compose(flow, base) {
            Ok(plan) => LinkOutcome {
                inputs: plan.targets.clone(),
                plan: Some(plan),
                report: None,
                run_id: None,
                changed: None,
                touched: None,
                changed_files: vec![],
                error: None,
                rechecked: true,
                continued: false,
            },
            Err(failed) => *failed,
        }
    }
}

/// Each link's agent: `--brand`, the link's own, its flow's, else the
/// configured default.
pub(super) fn link_brands(
    ws: &Workspace,
    args: &FlowArgs,
    chain: &Chain,
    flows: &[&Flow],
) -> Vec<String> {
    chain
        .links
        .iter()
        .zip(flows)
        .map(|(l, f)| {
            args.brand
                .clone()
                .or_else(|| l.brand.clone())
                .or_else(|| f.brand.clone())
                .unwrap_or_else(|| ws.config.default_brand.clone())
        })
        .collect()
}

/// The work folder's git tree (HEAD, status and diff), when it is in a git
/// repository: what a link could change besides its own files. Left out:
/// the link's declared outputs (writing them is its job, not a change to
/// what earlier links looked at), and auto's own files (its home and run
/// history, when they are inside the repository), besides `.auto/`.
fn tree_state(ws: &Workspace, plan: &Plan) -> Option<String> {
    use crate::handover::git;
    let dir = &plan.workdir;
    if !git::is_repo(dir) {
        return None;
    }
    let root = git::root(dir);
    let leave_out: Vec<String> = plan
        .outputs
        .iter()
        .chain([&ws.home, &history::runs_dir(&ws.home)])
        .filter_map(|p| inside(&root, p))
        .collect();
    Some(git::fingerprint_without(&root, &leave_out))
}

/// `path` relative to `root` with `/` between components, when it is
/// strictly inside it (symlinks resolved, so `/var` and `/private/var`
/// agree; a path that doesn't exist yet by its nearest existing folder).
fn inside(root: &Path, path: &Path) -> Option<String> {
    let root = root.canonicalize().ok()?;
    let mut base = path.to_path_buf();
    let mut rest = Vec::new();
    let real = loop {
        if let Ok(real) = base.canonicalize() {
            break real;
        }
        rest.push(base.file_name()?.to_os_string());
        base = base.parent()?.to_path_buf();
    };
    let rel = real.strip_prefix(&root).ok()?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .chain(rest.iter().rev().map(|p| p.to_string_lossy().into_owned()))
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Whether a link changed anything: its files, or anything else in its git
/// tree. Outside git, only a link that could not edit (plan autonomy) is
/// known to have changed nothing; any other is unknown (`None`).
fn touched(
    plan: &Plan,
    files_changed: bool,
    before: Option<String>,
    after: Option<String>,
) -> Option<bool> {
    if files_changed {
        return Some(true);
    }
    match (before, after) {
        (Some(a), Some(b)) => Some(a != b),
        _ => plan
            .steps
            .iter()
            .all(|s| s.request.autonomy == crate::config::Autonomy::Plan)
            .then_some(false),
    }
}

/// Mirror the links into the chain's live record.
fn sync(recorder: &Option<Recorder>, links: &[ChainLink]) {
    if let Some(rec) = recorder {
        let links = links.to_vec();
        let usage = total_usage(&links);
        rec.edit(|r| {
            set_progress(r, links);
            r.usage = usage;
        });
    }
}

/// A chain's progress in unit terms: one unit per link.
fn set_progress(r: &mut RunRecord, links: Vec<ChainLink>) {
    r.units_total = links.len();
    r.units_done = links
        .iter()
        .filter(|l| matches!(l.status.as_str(), "ok" | "failed" | "broken"))
        .count();
    r.units_ok = links.iter().filter(|l| l.status == "ok").count();
    r.chain = links;
}

/// Spend of the links that ran in *this* run (reused links cost nothing).
fn total_usage(links: &[ChainLink]) -> Usage {
    links
        .iter()
        .filter(|l| !l.reused)
        .fold(Usage::default(), |acc, l| acc.add(l.usage))
}

fn run_meta(args: &FlowArgs, paths: &[String], vars: &[(String, String)]) -> RunMeta {
    RunMeta {
        brand: args.brand.clone(),
        model: args.model.clone(),
        autonomy: args.autonomy.map(|a| a.label().to_string()),
        each: false,
        batch: None,
        jobs: 1,
        retries: args.retries,
        fallback: args.fallback.clone(),
        timeout: args.timeout,
        check: args.check.clone(),
        paths: paths.to_vec(),
        vars: vars.to_vec(),
        var_defaults: Vec::new(),
        note: args.note.clone(),
        passthrough: args.passthrough.clone(),
        dirs: dirspec::from_flags(&args.dirs, &args.read_dirs),
        then: args.then.clone(),
        max_cost: args.max_cost,
        raise_cost: args.raise_cost,
        resume: None,
        saved_chain: None,
    }
}

fn cwd() -> String {
    std::env::current_dir()
        .map(|d| d.display().to_string())
        .unwrap_or_default()
}
