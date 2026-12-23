//! Small helpers of a chain run: what a link touched, the work folder's
//! state, and the chain record's progress, usage and options.

use super::*;

/// The work folder's git tree (HEAD, status and diff), when it is in a git
/// repository: what a link could change besides its own files. Left out:
/// the link's declared outputs (writing them is its job, not a change to
/// what earlier links looked at), and auto's own files (its home and run
/// history, when they are inside the repository), besides `.auto/`.
pub(super) fn tree_state(ws: &Workspace, plan: &Plan) -> Option<String> {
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
pub(super) fn inside(root: &Path, path: &Path) -> Option<String> {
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
pub(super) fn touched(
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
pub(super) fn sync(recorder: &Option<Recorder>, links: &[ChainLink]) {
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
pub(super) fn set_progress(r: &mut RunRecord, links: Vec<ChainLink>) {
    r.units_total = links.len();
    r.units_done = links
        .iter()
        .filter(|l| matches!(l.status.as_str(), "ok" | "failed" | "broken"))
        .count();
    r.units_ok = links.iter().filter(|l| l.status == "ok").count();
    r.chain = links;
}

/// Spend of the links that ran in *this* run (reused links cost nothing).
pub(super) fn total_usage(links: &[ChainLink]) -> Usage {
    links
        .iter()
        .filter(|l| !l.reused)
        .fold(Usage::default(), |acc, l| acc.add(l.usage))
}

pub(super) fn run_meta(args: &FlowArgs, paths: &[String], vars: &[(String, String)]) -> RunMeta {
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

pub(super) fn cwd() -> String {
    std::env::current_dir()
        .map(|d| d.display().to_string())
        .unwrap_or_default()
}
