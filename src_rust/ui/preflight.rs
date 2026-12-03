//! The check before a run from the UI. The Run dialog composes the run
//! with its choices exactly as the run will (`compose::plan` for a flow,
//! `chain::check_new_run` for a chain) and, if it can't start, says why in the
//! UI's own words, naming the key that fixes it. The UI then stays open
//! instead of stepping aside for a run that fails at once.
//!
//! Nothing runs and nothing is written: composing is read-only.

use crate::catalog::{Catalog, Flow};
use crate::chain::{self, Chain};
use crate::cli::FlowArgs;
use crate::compose::{self, Missing};
use crate::config::Workspace;

/// What the Run dialog says when the run needs a target and has none.
pub const NEEDS_TARGET: &str =
    "it needs a target. Mark a file or folder with space, or press . to use this folder.";

/// Why a run can't start, worded for the Run dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub reason: String,
    /// The flow needs a target and none is marked.
    pub needs_target: bool,
}

impl Refusal {
    fn new(reason: impl Into<String>) -> Refusal {
        Refusal {
            reason: reason.into(),
            needs_target: false,
        }
    }

    fn target() -> Refusal {
        Refusal {
            reason: NEEDS_TARGET.into(),
            needs_target: true,
        }
    }
}

/// Can `flow` start with `args` (as the Run dialog would launch it)?
pub fn check(ws: &Workspace, cat: &Catalog, flow: &Flow, args: &FlowArgs) -> Result<(), Refusal> {
    variables(cat, flow, args)?;
    agent(ws, flow, args)?;
    match Chain::from_run(flow, &args.then) {
        Some(chain) => chain_check(ws, cat, &chain, args),
        None => compose::plan(ws, cat, flow, &crate::actions::run_options(args))
            .map(|_| ())
            .map_err(|e| worded(&e)),
    }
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
    Err(Refusal::new(set_first(&missing)))
}

fn set_first(names: &[String]) -> String {
    let (what, it) = if names.len() == 1 {
        ("a value", "it")
    } else {
        ("values", "them")
    };
    format!(
        "it needs {what} for {}. Press ctrl+v to set {it}.",
        names.join(", ")
    )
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
    Err(Refusal::new(format!(
        "auto doesn't know the agent '{id}'. Press ctrl+b to choose another."
    )))
}

/// A chain: its own defaults, then every link composed against what it
/// will receive, before any link runs.
fn chain_check(
    ws: &Workspace,
    cat: &Catalog,
    chain: &Chain,
    args: &FlowArgs,
) -> Result<(), Refusal> {
    if args.each {
        return Err(Refusal::new(
            "a chain runs once for all its files. Press ctrl+e for one run for all.",
        ));
    }
    let mut args = args.clone();
    chain::saved_defaults(cat, chain, &mut args)
        .and_then(|()| chain::check_new_run(ws, cat, chain, &args))
        .map_err(|e| worded(&e))
}

/// An error from composing, in the UI's words.
fn worded(e: &anyhow::Error) -> Refusal {
    for cause in e.chain() {
        match cause.downcast_ref::<Missing>() {
            Some(Missing::Target { .. }) => return Refusal::target(),
            Some(Missing::Vars { names, .. }) => return Refusal::new(set_first(names)),
            None => {}
        }
    }
    let text = format!("{e:#}");
    let first = text.lines().next().unwrap_or("").trim();
    Refusal::new(first.to_string())
}
