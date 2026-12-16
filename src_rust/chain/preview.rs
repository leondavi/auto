//! What a chain would hand from link to link, predicted without running
//! anything. The UI's chain builder shows it live while links are added,
//! removed or reordered.
//!
//! Every link is composed the same way a real run composes it (see
//! [`super::check::plan_ahead`]), against the input it would receive.
//! What isn't known yet is filled with a placeholder: the files the user
//! picks when running become `<your files>`, and a variable without a
//! value becomes `<name>`, so later links can still be predicted.

use std::path::{Path, PathBuf};

use super::check::handover_of;
use super::link_options;
use crate::catalog::{Catalog, Flow, LinkSpec};
use crate::cli::FlowArgs;
use crate::compose::{self, Plan};
use crate::config::Workspace;

/// Stands for the files the user picks when running the chain.
pub const PICKED: &str = "<your files>";

/// How many unknown output variables one link may need before we stop
/// guessing (each is found by composing again).
const MAX_GUESSES: usize = 8;

/// The predicted handover of a whole chain.
#[derive(Debug, Clone, Default)]
pub struct Preview {
    pub links: Vec<LinkPreview>,
    /// Problems that make it no chain at all (too few links, a link that
    /// doesn't exist or is a chain itself). Nothing can be saved or run.
    pub blocking: Vec<String>,
    /// Things worth knowing that don't stop it (two links writing the
    /// same file).
    pub warnings: Vec<String>,
}

/// One link's predicted input, output and needs.
#[derive(Debug, Clone, Default)]
pub struct LinkPreview {
    /// The flow exists and is not a chain.
    pub found: bool,
    pub gets: Gets,
    /// Files it hands to the next link (relative to the current folder
    /// where possible; [`PICKED`] for the user's files).
    pub hands: Vec<String>,
    /// The flow declares `outputs` (else it hands on its own files).
    pub hands_outputs: bool,
    /// Variables it needs that nothing gives a value yet.
    pub needs: Vec<String>,
    /// Why it couldn't start, or has nothing to hand on.
    pub problems: Vec<String>,
}

/// What a link works on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gets {
    /// The first link: the files picked when running, else these defaults.
    Start { defaults: Vec<String> },
    /// The outputs of link `from` (0-based).
    Outputs { from: usize, files: Vec<String> },
    /// The same files link `from` worked on.
    Same { from: usize, files: Vec<String> },
}

impl Default for Gets {
    fn default() -> Self {
        Gets::Start { defaults: vec![] }
    }
}

/// Predict `links`. `files` and `vars` are the chain's own defaults (a
/// saved chain's `files` and variable defaults); both may be empty.
pub fn preview(
    ws: &Workspace,
    cat: &Catalog,
    links: &[LinkSpec],
    files: &[String],
    vars: &[compose::VarDefault],
) -> Preview {
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut out = Preview::default();
    if links.len() < 2 {
        out.blocking
            .push("a chain needs at least two links: add another flow".into());
    }
    // What the next link receives: (declared outputs?, absolute paths).
    let mut input: Option<(bool, Vec<String>)> = None;
    let mut written: Vec<(String, usize)> = Vec::new();
    for (i, spec) in links.iter().enumerate() {
        let mut link = LinkPreview {
            gets: gets(i, &input, files, cat.flow(&spec.flow), &cwd),
            ..LinkPreview::default()
        };
        let flow = match find(cat, spec, i) {
            Ok(flow) => flow,
            Err(why) => {
                out.blocking.push(why);
                out.links.push(link);
                // Unknown: assume the user's files carry on, so the links
                // after it can still be predicted.
                input = Some((false, vec![PICKED.to_string()]));
                continue;
            }
        };
        link.found = true;
        let paths = input.as_ref().map(|(_, p)| p.clone());
        let (plan, needs) = plan_link(ws, cat, flow, spec, paths.as_deref(), files, vars, i);
        link.needs = needs;
        let handed = match plan {
            Ok(plan) => {
                for o in &plan.outputs {
                    let shown = show(o, &cwd);
                    if let Some((_, j)) = written.iter().find(|(w, _)| *w == shown) {
                        out.warnings.push(format!(
                            "links {} and {} both write {shown}: give one of them its own variables",
                            j + 1,
                            i + 1
                        ));
                    }
                    written.push((shown, i));
                }
                Some((!plan.outputs.is_empty(), handover_of(&plan)))
            }
            Err(e) => {
                link.problems.push(format!("can't start: {e}"));
                None
            }
        };
        let (outputs, files_out) = handed.unwrap_or_else(|| guess_handover(flow, paths));
        link.hands_outputs = outputs;
        link.hands = files_out.iter().map(|p| show(p, &cwd)).collect();
        if let Some(next) = links.get(i + 1).and_then(|n| cat.flow(&n.flow)) {
            if files_out.is_empty() && next.files.is_empty() {
                link.problems.push(format!(
                    "has nothing to hand to {}: it declares no outputs and works on no files",
                    next.name
                ));
            }
        }
        input = Some((
            outputs,
            files_out.iter().map(|p| p.display().to_string()).collect(),
        ));
        out.links.push(link);
    }
    out
}

/// The flow of link `i`, if it can be a link.
fn find<'c>(cat: &'c Catalog, spec: &LinkSpec, i: usize) -> Result<&'c Flow, String> {
    let flow = cat
        .require_flow(&spec.flow)
        .map_err(|e| format!("link {}: {e}", i + 1))?;
    if flow.is_chain() {
        return Err(format!(
            "link {} ({}) is a chain itself, and chains can't contain chains",
            i + 1,
            flow.name
        ));
    }
    Ok(flow)
}

/// What link `i` works on, in the user's terms.
fn gets(
    i: usize,
    input: &Option<(bool, Vec<String>)>,
    files: &[String],
    flow: Option<&Flow>,
    cwd: &Path,
) -> Gets {
    let shown = |list: &[String]| list.iter().map(|p| show(Path::new(p), cwd)).collect();
    match input {
        _ if i == 0 => Gets::Start {
            defaults: if files.is_empty() {
                flow.map(|f| f.files.clone()).unwrap_or_default()
            } else {
                files.to_vec()
            },
        },
        Some((true, list)) => Gets::Outputs {
            from: i - 1,
            files: shown(list),
        },
        _ => Gets::Same {
            from: i.saturating_sub(1),
            files: input.as_ref().map(|(_, l)| shown(l)).unwrap_or_default(),
        },
    }
}

/// Compose link `i` against its input, filling unknown variables with
/// placeholders. Returns the plan and the variables that had none.
#[allow(clippy::too_many_arguments)]
fn plan_link(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    spec: &LinkSpec,
    input: Option<&[String]>,
    files: &[String],
    vars: &[compose::VarDefault],
    i: usize,
) -> (Result<Plan, String>, Vec<String>) {
    let mut needs = required_without_value(flow, spec, vars);
    loop {
        // The chain's defaults are filled in per link, as in a real run.
        let args = FlowArgs {
            vars: needs
                .iter()
                .map(|n| (n.clone(), format!("<{n}>")))
                .collect(),
            var_defaults: vars.to_vec(),
            ..FlowArgs::default()
        };
        let result = match input {
            Some(paths) => compose_link(ws, cat, flow, &args, spec, paths, i, true),
            None => first_link(ws, cat, flow, &args, spec, files),
        };
        match result {
            Err(e) if needs.len() < MAX_GUESSES => match var_asked_for(&e) {
                Some(name) if !needs.contains(&name) => needs.push(name),
                _ => return (Err(e), needs),
            },
            other => return (other, needs),
        }
    }
}

/// The first link: the chain's files, else the flow's own defaults, else
/// (or when those match nothing) the files the user will pick.
fn first_link(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    args: &FlowArgs,
    spec: &LinkSpec,
    files: &[String],
) -> Result<Plan, String> {
    if !files.is_empty() || !flow.files.is_empty() {
        let found = compose_link(ws, cat, flow, args, spec, files, 0, false);
        if found.as_ref().is_ok_and(|p| !p.targets.is_empty()) {
            return found;
        }
    }
    compose_link(ws, cat, flow, args, spec, &[PICKED.to_string()], 0, true)
}

#[allow(clippy::too_many_arguments)]
fn compose_link(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    args: &FlowArgs,
    spec: &LinkSpec,
    paths: &[String],
    i: usize,
    literal: bool,
) -> Result<Plan, String> {
    let base = link_options(args, spec, paths, i, literal);
    compose::plan(ws, cat, flow, &base).map_err(|e| format!("{e:#}"))
}

/// Required variables of `flow` that neither the link nor the chain sets.
fn required_without_value(
    flow: &Flow,
    spec: &LinkSpec,
    vars: &[compose::VarDefault],
) -> Vec<String> {
    flow.vars
        .iter()
        .filter(|v| v.required && v.default.is_none())
        .filter(|v| !spec.vars.contains_key(&v.name) && !vars.iter().any(|d| d.name == v.name))
        .map(|v| v.name.clone())
        .collect()
}

/// The variable a compose error asks for (`… pass --var out=…`).
fn var_asked_for(error: &str) -> Option<String> {
    let rest = &error[error.find("--var ")? + 6..];
    let name: String = rest
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    (!name.is_empty()).then_some(name)
}

/// When a link can't be composed: its declared outputs as written, else
/// the files it was given.
fn guess_handover(flow: &Flow, input: Option<Vec<String>>) -> (bool, Vec<PathBuf>) {
    if flow.outputs.is_empty() {
        let files = input.unwrap_or_else(|| vec![PICKED.to_string()]);
        (false, files.into_iter().map(PathBuf::from).collect())
    } else {
        (true, flow.outputs.iter().map(PathBuf::from).collect())
    }
}

/// A path as the user thinks of it: relative to where auto runs.
fn show(path: &Path, cwd: &Path) -> String {
    path.strip_prefix(cwd).unwrap_or(path).display().to_string()
}
