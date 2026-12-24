//! The chain's checks: before anything runs (every link exists and can be
//! composed against the input it will receive) and after each link (did
//! it succeed, and is what it hands over usable?).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};

use super::{link_options, Chain, LinkOutcome};
use crate::catalog::{Catalog, Flow};
use crate::cli::FlowArgs;
use crate::compose::{self, Plan};
use crate::config::Workspace;
use crate::exec;
use crate::history;

/// Largest set of handed-over files a chain snapshots (per link), so
/// `auto resume` can restore exactly what the next link received.
const SNAPSHOT_LIMIT: u64 = 20 * 1024 * 1024;

/// The chain's flows, in order: each must exist and not be a chain itself.
pub fn flows<'c>(cat: &'c Catalog, chain: &Chain) -> Result<Vec<&'c Flow>> {
    if chain.links.len() < 2 {
        bail!(
            "a chain needs at least two links — to gate a single flow, give that flow a \"check\" \
             (or run it with --check \"<command>\"); a failing check fails the run"
        );
    }
    let mut flows = Vec::new();
    for (i, link) in chain.links.iter().enumerate() {
        let flow = cat
            .require_flow(&link.flow)
            .with_context(|| format!("link {} of the chain", i + 1))?;
        if flow.is_chain() {
            bail!(
                "link {} ({}) is itself a chain — chains can't contain chains",
                i + 1,
                flow.name
            );
        }
        flows.push(flow);
    }
    Ok(flows)
}

/// Every link's plan as predicted before running, plus warnings.
pub struct Ahead {
    pub plans: Vec<Option<Plan>>,
    pub warnings: Vec<String>,
    /// Each link continues the previous link's conversation (as planned).
    pub continues: Vec<bool>,
}

/// Compose every link from `from` on against the input it is predicted to
/// receive (the previous link's outputs, else its targets), so a link that
/// can't start fails *before* earlier links are paid for.
#[allow(clippy::too_many_arguments)]
pub fn plan_ahead(
    ws: &Workspace,
    cat: &Catalog,
    chain: &Chain,
    flows: &[&Flow],
    args: &FlowArgs,
    from: usize,
    input: &[String],
    literal_input: bool,
) -> Result<Ahead> {
    let mut plans = vec![None; flows.len()];
    // The chain flow's own keys (each link's are checked by its plan).
    let mut warnings = chain
        .saved
        .as_deref()
        .and_then(|n| cat.flow(n))
        .map(Flow::key_warnings)
        .unwrap_or_default();
    // A `--var` no link (nor the chain) declares or uses: a misspelt key.
    let mut extra: Vec<&str> = chain
        .links
        .iter()
        .filter_map(|l| l.check.as_deref())
        .collect();
    extra.extend(
        chain
            .links
            .iter()
            .flat_map(|l| l.vars.values().map(String::as_str)),
    );
    extra.extend(args.check.as_deref());
    let mut all: Vec<&Flow> = flows.to_vec();
    all.extend(chain.saved.as_deref().and_then(|n| cat.flow(n)));
    warnings.extend(compose::unused_vars(cat, &all, &args.vars, &extra));
    let mut continues = vec![false; flows.len()];
    // What each link's conversation holds of auto's prompts, for the link
    // that continues it.
    let mut said: Vec<Option<String>> = vec![None; flows.len()];
    let mut paths = input.to_vec();
    let mut outputs_seen: Vec<(PathBuf, usize)> = Vec::new();
    for i in from..flows.len() {
        let mut base = link_options(args, &chain.links[i], &paths, i, i > from || literal_input);
        base.note = (i == from).then(|| args.note.clone()).flatten();
        base.chain_tools = compose::chain_tools(flows, &super::link_brands(ws, args, chain, flows));
        super::findings::predict(&mut base, chain, flows, i);
        let can_start = |base: &compose::RunOptions| {
            compose::plan(ws, cat, flows[i], base).with_context(|| {
                format!(
                    "link {} of {} ({}) can't start",
                    i + 1,
                    flows.len(),
                    flows[i].name
                )
            })
        };
        let mut plan = can_start(&base)?;
        if chain.links[i].session == Some(crate::catalog::flow::LinkSession::Continue) {
            let prev = i.checked_sub(1).and_then(|p| plans[p].as_ref());
            let earlier = i.checked_sub(1).and_then(|p| said[p].clone());
            match super::thread::planned(ws, prev, earlier.as_deref(), &plan) {
                Ok(c) => {
                    said[i] = Some(c.said.clone());
                    base.continues = Some(c);
                    plan = can_start(&base)?;
                    continues[i] = true;
                }
                // A resume starting here: the earlier link doesn't run again,
                // so there is no conversation to continue (said when it runs).
                Err(_) if i == from && i > 0 => {}
                Err(why) => warnings.push(format!(
                    "link {} ({}) will start a new conversation instead of continuing the previous link's: {why}",
                    i + 1,
                    flows[i].name
                )),
            }
        }
        // A link check runs with the link's variables (it may use its own
        // braces, so only a warning).
        if let Some(check) = &chain.links[i].check {
            let label = format!("link {} ({})'s check", i + 1, flows[i].name);
            warnings.extend(compose::check_placeholders(&label, check, &plan.vars));
        }
        for out in &plan.outputs {
            if let Some((_, j)) = outputs_seen.iter().find(|(p, _)| p == out) {
                warnings.push(format!(
                    "links {} and {} both write {} — give one of them its own \"vars\" in the chain",
                    j + 1,
                    i + 1,
                    out.display()
                ));
            }
            outputs_seen.push((out.clone(), i));
        }
        paths = handover_of(&plan)
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        plans[i] = Some(plan);
    }
    Ok(Ahead {
        plans,
        warnings,
        continues,
    })
}

/// What a link hands over: its declared outputs, else its targets.
pub fn handover_of(plan: &Plan) -> Vec<PathBuf> {
    if plan.outputs.is_empty() {
        plan.targets.clone()
    } else {
        plan.outputs.clone()
    }
}

/// The handover verdict for one link.
pub struct Verdict {
    pub status: &'static str,
    pub files: Vec<PathBuf>,
    pub problems: Vec<String>,
    pub check_ok: Option<bool>,
}

/// Did the link succeed, and is what it hands over usable?
pub fn verify(
    flow: &Flow,
    outcome: &LinkOutcome,
    checks: &[&str],
    next: Option<&Flow>,
    timeout: Option<u64>,
) -> Verdict {
    let failed = |problem: String| Verdict {
        status: "failed",
        files: vec![],
        problems: vec![problem],
        check_ok: None,
    };
    if let Some(e) = &outcome.error {
        return failed(format!("{} could not run: {e}", flow.name));
    }
    let Some(plan) = &outcome.plan else {
        return failed(format!("{} did not run", flow.name));
    };
    match &outcome.report {
        Some(report) if !report.ok => {
            let why = report
                .units
                .iter()
                .find(|u| !u.ok)
                .map(|u| u.failure())
                .unwrap_or_else(|| "failed".into());
            return failed(format!("{} failed: {why}", flow.name));
        }
        None if !outcome.rechecked => return failed(format!("{} did not run", flow.name)),
        _ => {}
    }

    let files = handover_of(plan);
    let mut problems = Vec::new();
    for f in &files {
        match fs::metadata(f) {
            Err(_) => problems.push(format!("{} is missing", f.display())),
            Ok(m) if m.is_file() && m.len() == 0 => {
                problems.push(format!("{} is empty", f.display()))
            }
            Ok(m) if m.is_dir() && fs::read_dir(f).is_ok_and(|mut d| d.next().is_none()) => {
                problems.push(format!("the folder {} is empty", f.display()))
            }
            Ok(_) => {}
        }
    }
    if let Some(next) = next {
        if files.is_empty() && next.files.is_empty() {
            problems.push(format!(
                "nothing to hand over to {}: {} declared no outputs and had no target files",
                next.name, flow.name
            ));
        }
    }
    let mut check_ok = None;
    for cmd in checks {
        if !problems.is_empty() {
            break;
        }
        let c = exec::handover_check(cmd, plan, &files, timeout.map(Duration::from_secs));
        check_ok = Some(check_ok.unwrap_or(true) && c.ok);
        if !c.ok {
            let why = c
                .output
                .lines()
                .rev()
                .map(str::trim)
                .find(|l| !l.is_empty());
            problems.push(match why {
                Some(line) => format!("handover check `{}` failed: {line}", c.command),
                None => format!("handover check `{}` failed", c.command),
            });
        }
    }
    Verdict {
        status: if problems.is_empty() { "ok" } else { "broken" },
        files,
        problems,
        check_ok,
    }
}

/// Copy link `index`'s handed-over files into the history, so a resume
/// can restore exactly what the next link received. Only plain files,
/// at most [`SNAPSHOT_LIMIT`] in total. Returns the snapshot folder.
pub fn snapshot(home: &Path, chain_id: &str, index: usize, files: &[PathBuf]) -> Option<String> {
    let mut total = 0;
    for f in files {
        let m = fs::metadata(f).ok()?;
        if !m.is_file() {
            return None;
        }
        total += m.len();
    }
    if files.is_empty() || total > SNAPSHOT_LIMIT {
        return None;
    }
    let dir = snapshot_dir(home, chain_id, index);
    fs::create_dir_all(&dir).ok()?;
    for (k, f) in files.iter().enumerate() {
        fs::copy(f, dir.join(snapshot_name(k, f))).ok()?;
    }
    Some(dir.display().to_string())
}

/// `<history>/<chain id>.handover/<link>/`.
pub fn snapshot_dir(home: &Path, chain_id: &str, index: usize) -> PathBuf {
    history::runs_dir(home)
        .join(format!("{chain_id}{}", history::SNAPSHOT_SUFFIX))
        .join(index.to_string())
}

/// `<k>-<file name>`: unique even when two files share a name.
pub fn snapshot_name(k: usize, file: &Path) -> String {
    let name = file
        .file_name()
        .map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
    format!("{k}-{name}")
}

/// Copy the handover snapshot of link `index` from an earlier run's folder
/// (`from`) into this run's own. Only the snapshot's files (`<k>-<name>`);
/// KAT's files are carried by [`super::findings`]. The new folder, or
/// `None` when there was nothing to copy.
pub fn carry_snapshot(home: &Path, chain_id: &str, index: usize, from: &Path) -> Option<String> {
    let to = snapshot_dir(home, chain_id, index);
    if to == from {
        return Some(to.display().to_string());
    }
    let files: Vec<PathBuf> = fs::read_dir(from)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.split_once('-'))
                .is_some_and(|(k, _)| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()))
        })
        .collect();
    if files.is_empty() {
        return None;
    }
    fs::create_dir_all(&to).ok()?;
    for f in &files {
        fs::copy(f, to.join(f.file_name()?)).ok()?;
    }
    Some(to.display().to_string())
}
