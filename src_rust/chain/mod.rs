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
pub(crate) use findings::WHOLE_FILE as WHOLE_KAT_FILE;
#[cfg(all(test, unix))]
mod kat_tests;
mod output;
pub mod preview;
pub mod resume;
#[cfg(all(test, unix))]
mod tests;
mod thread;

mod execute;
mod progress;

pub use execute::*;
use progress::*;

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
                    continues: Some(compose::Continued {
                        system: t.shape.system.clone(),
                        said: t.said.clone(),
                    }),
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
