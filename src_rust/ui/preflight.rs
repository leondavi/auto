//! The check before a run from the UI. The Run wizard composes the run
//! with its choices exactly as the run will (`compose::plan` for a flow,
//! `chain::check_new_run` for a chain) and, if it can't start, says why in
//! the wizard's own words: what is missing and where to fix it (which
//! step). The UI then stays open instead of stepping aside for a run that
//! fails at once.
//!
//! Nothing runs and nothing is written: composing is read-only.

use crate::catalog::{Catalog, Flow};
use crate::chain::{self, Chain};
use crate::cli::FlowArgs;
use crate::compose::{self, Missing};
use crate::config::Workspace;

/// What the wizard says when the run needs a target and has none.
pub const NEEDS_TARGET: &str =
    "this flow needs something to work on: pick This folder or choose files";

/// What the wizard says when a chain is set to one run per file.
pub const CHAIN_EACH: &str =
    "a chain runs once for all its files: switch to One run for all the files";

/// Where in the wizard a refusal is fixed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixAt {
    /// Step 1: what the run works on (and one run per file).
    Targets,
    /// Step 2: variables, agent and the other settings.
    Settings,
    /// Nothing the wizard can change (a flow file to fix, say).
    Elsewhere,
}

/// Why a run can't start, worded for the wizard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub reason: String,
    pub fix: FixAt,
}

impl Refusal {
    fn new(reason: impl Into<String>, fix: FixAt) -> Refusal {
        Refusal {
            reason: reason.into(),
            fix,
        }
    }
}

/// Can `flow` start with `args` (as the wizard would launch it)? If it
/// can, the warnings composing it gave (targets that don't exist yet…).
pub fn check(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    args: &FlowArgs,
) -> Result<Vec<String>, Refusal> {
    variables(cat, flow, args)?;
    agent(ws, flow, args)?;
    fallback(ws, args)?;
    match Chain::from_run(flow, &args.then) {
        Some(chain) => chain_check(ws, cat, &chain, args),
        None => {
            batch(cat, flow, args)?;
            // As `--dry-run` says them: the plan's warnings (with what the
            // agent can't do of what the run asks), then the fallbacks'.
            let base = crate::actions::run_options(args);
            let mut plan = compose::plan(ws, cat, flow, &base).map_err(|e| worded(&e))?;
            if !args.per_unit() {
                let one = crate::exec::one_target_warning(cat, flow, &plan);
                plan.warnings.extend(one);
            }
            if let Some(step) = plan.steps.first() {
                let autonomy = step.request.autonomy;
                let unchecked = compose::unchecked_edits(flow, autonomy, args.check.as_deref());
                plan.warnings.extend(unchecked);
            }
            let fallbacks = crate::exec::fallback_gaps(ws, cat, flow, &base, &args.fallback);
            plan.warnings.extend(fallbacks);
            Ok(plan.warnings)
        }
    }
}

/// Does `flow` (a chain: its first link) work on a target (`{{path}}` or
/// `{{files}}` in a prompt, an output, a folder, the check or a variable
/// default)? Then a run needs files or a folder.
pub fn needs_target(cat: &Catalog, flow: &Flow) -> bool {
    let first = match flow.chain.first() {
        Some(link) => cat.flow(link.flow()),
        None => Some(flow),
    };
    first.is_some_and(|f| {
        crate::catalog::resolve_prompts(cat, f)
            .is_ok_and(|prompts| compose::uses_targets(f, &prompts, &[]))
    })
}

/// Required variables (a chain's links' too) without a value.
fn variables(cat: &Catalog, flow: &Flow, args: &FlowArgs) -> Result<(), Refusal> {
    let missing: Vec<String> = chain::required_vars(flow, cat)
        .into_iter()
        .filter(|name| !args.vars.iter().any(|(k, _)| k == name))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(Refusal::new(needs_values(&missing), FixAt::Settings))
}

/// "out is required: give it a value in Settings".
pub fn needs_values(names: &[String]) -> String {
    let (list, verb, what) = match names {
        [] => return String::new(),
        [one] => (one.clone(), "is", "it a value"),
        [rest @ .., last] => (
            format!("{} and {last}", rest.join(", ")),
            "are",
            "them values",
        ),
    };
    format!("{list} {verb} required: give {what} in Settings")
}

/// The agent the run starts with must be one auto knows.
fn agent(ws: &Workspace, flow: &Flow, args: &FlowArgs) -> Result<(), Refusal> {
    let id = args
        .brand
        .clone()
        .or_else(|| flow.brand.clone())
        .unwrap_or_else(|| ws.config.default_brand.clone());
    if crate::brands::find(&ws.config, &id).is_some() {
        return Ok(());
    }
    Err(Refusal::new(
        format!("auto doesn't know the agent '{id}': choose another in Settings"),
        FixAt::Settings,
    ))
}

/// The agents to fall back to must be ones auto knows (as a run checks).
fn fallback(ws: &Workspace, args: &FlowArgs) -> Result<(), Refusal> {
    for b in &args.fallback {
        if let Err(e) = crate::commands::check_brand(ws, Some(b)) {
            return Err(Refusal::new(
                format!("fallback: {e:#} — fix it in Settings › More options"),
                FixAt::Settings,
            ));
        }
    }
    Ok(())
}

/// Several files per agent (`--batch`) needs prompts that name them all
/// (`{{files}}`), as the run itself checks.
fn batch(cat: &Catalog, flow: &Flow, args: &FlowArgs) -> Result<(), Refusal> {
    if args.batch.is_none_or(|n| n < 2) {
        return Ok(());
    }
    match crate::exec::batch_refusal(cat, flow) {
        Ok(Some(why)) => Err(Refusal::new(why, FixAt::Targets)),
        Ok(None) => Ok(()),
        Err(e) => Err(worded(&e)),
    }
}

/// A chain: its own defaults, then every link composed against what it
/// will receive, before any link runs. Its warnings, as `--dry-run` says
/// them.
fn chain_check(
    ws: &Workspace,
    cat: &Catalog,
    chain: &Chain,
    args: &FlowArgs,
) -> Result<Vec<String>, Refusal> {
    if args.per_unit() {
        return Err(Refusal::new(CHAIN_EACH, FixAt::Targets));
    }
    let mut args = args.clone();
    chain::saved_defaults(cat, chain, &mut args)
        .and_then(|()| chain::check_new_run(ws, cat, chain, &args))
        .map_err(|e| worded(&e))
}

/// An error from composing, in the wizard's words.
fn worded(e: &anyhow::Error) -> Refusal {
    for cause in e.chain() {
        match cause.downcast_ref::<Missing>() {
            Some(Missing::Target { .. }) => return Refusal::new(NEEDS_TARGET, FixAt::Targets),
            Some(Missing::Vars { names, .. }) => {
                return Refusal::new(needs_values(names), FixAt::Settings)
            }
            None => {}
        }
    }
    let text = format!("{e:#}");
    let first = text.lines().next().unwrap_or("").trim();
    Refusal::new(first.to_string(), FixAt::Elsewhere)
}
