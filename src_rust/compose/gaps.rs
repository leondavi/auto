//! What a flow asks for that its agent can't give: read-only folders the
//! CLI can't enforce, command rules it reads differently, tools it can't
//! narrow, cost caps it can't count (shown before a run).

use super::*;

/// Read-only folders that contradict the flow stop the run before anything
/// is paid for: the work folder, a declared output or a target the flow
/// must edit inside one could never be written by an agent that enforces
/// read-only. A writable folder inside one only gets a warning.
pub(super) fn read_only_conflicts(
    flow: &Flow,
    workdir: &Path,
    targets: &[PathBuf],
    outputs: &[PathBuf],
    read_only: &[PathBuf],
    writable: &[PathBuf],
    warnings: &mut Vec<String>,
) -> Result<()> {
    let inside = |p: &Path| read_only.iter().find(|r| within(p, r));
    if let Some(r) = inside(workdir) {
        bail!(
            "the read-only folder {} contains the work folder {} — the agent could change nothing; \
             name a folder beside the work folder instead",
            r.display(),
            workdir.display()
        );
    }
    for o in outputs {
        if let Some(r) = inside(o) {
            bail!(
                "flow '{}' must write {}, which is inside the read-only folder {}",
                flow.name,
                o.display(),
                r.display()
            );
        }
    }
    if flow.must_edit {
        for t in targets {
            if let Some(r) = inside(t) {
                bail!(
                    "flow '{}' edits its targets in place, but {} is inside the read-only folder {}",
                    flow.name,
                    t.display(),
                    r.display()
                );
            }
        }
    }
    for w in writable {
        if let Some(r) = inside(w) {
            warnings.push(format!(
                "{} is inside the read-only folder {} — agents that enforce read-only won't write there either",
                w.display(),
                r.display()
            ));
        }
    }
    Ok(())
}

/// What a flow's `tools` leave out that the rest of the flow needs.
pub(crate) fn tool_gaps(
    tools: &[crate::catalog::Tool],
    allow_commands: &[String],
    writes: bool,
    autonomy: Autonomy,
) -> Vec<String> {
    use crate::catalog::Tool;
    let mut out = Vec::new();
    if !allow_commands.is_empty() && !tools.contains(&Tool::Shell) {
        out.push(format!(
            "the flow's allow_commands ({}) need the \"shell\" tool, which its \"tools\" leave out — add \"shell\" or drop them",
            allow_commands.join(", ")
        ));
    }
    if writes
        && autonomy != Autonomy::Plan
        && !tools.contains(&Tool::Edit)
        && !tools.contains(&Tool::Shell)
    {
        out.push(
            "the flow must write files (outputs or must_edit), but its \"tools\" leave out \"edit\" — add it".into(),
        );
    }
    out
}

/// What an agent's CLI can't do of what a run asks, or does wider than
/// asked ([`capability_gaps`]).
#[derive(Debug, Default)]
pub(crate) struct Gaps {
    /// One warning per read-only folder the CLI can't keep read-only.
    pub read_only: Vec<String>,
    /// Those folders.
    pub unenforced: Vec<PathBuf>,
    /// Read-only folders are kept from the agent's file edits, but not from
    /// the commands the flow allows (they need [`commands_reach_read_only`]).
    pub commands_unchecked: bool,
    /// The rest: command rules, the cost cap, autonomy, tools.
    pub other: Vec<String>,
}

/// Every gap between what `req` asks of agent `brand` (`adapter`: `None`
/// when it is unknown) and what its CLI does, worked out from the brand's
/// capabilities in one place: read-only folders it can't enforce, command
/// rules it can't match or matches wider, a cost cap (`capped`) it can't
/// be counted against, an autonomy it doesn't get, a flow that must write
/// (`writes`) under `plan`, and tools it can't narrow.
pub(crate) fn capability_gaps(
    adapter: Option<&dyn crate::brands::Brand>,
    brand: &str,
    req: &AgentRequest,
    workdir: &Path,
    writes: bool,
    capped: bool,
) -> Gaps {
    let mut gaps = Gaps::default();
    // Kept read-only as far as the CLI allows; the agent is told in any
    // case. Never claim more than that.
    for dir in &req.read_only_dirs {
        let gap = match adapter {
            Some(a) => a.read_only_gap(dir, req, workdir),
            None => Some(format!("{brand} is not a known agent")),
        };
        if let Some(why) = gap {
            gaps.read_only.push(format!(
                "{} is meant to be read-only, but {why} — auto checks it after each step and fails the step if it changed",
                dir.display()
            ));
            gaps.unenforced.push(dir.clone());
        }
    }
    let Some(a) = adapter else {
        return gaps;
    };
    // A read-only folder is protected from the agent's file edits, not from
    // the shell commands the flow allows (`git -C *` can also reset or
    // push). A CLI that doesn't read them (Codex) keeps every command in
    // its sandbox.
    gaps.commands_unchecked = a.reads_allow_commands()
        && !req.allow_commands.is_empty()
        && req
            .read_only_dirs
            .iter()
            .any(|d| !gaps.unenforced.contains(d));
    // Command rules: entries with the same gap are said together.
    let mut by_gap: Vec<(String, Vec<String>)> = Vec::new();
    for pattern in &req.allow_commands {
        let Some(gap) = a.command_rule_gap(pattern, req.autonomy) else {
            continue;
        };
        let quoted = format!("\"{pattern}\"");
        match by_gap.iter_mut().find(|(g, _)| *g == gap) {
            Some((_, list)) => list.push(quoted),
            None => by_gap.push((gap, vec![quoted])),
        }
    }
    for (gap, list) in by_gap {
        gaps.other
            .push(format!("allow_commands {}: {gap}", list.join(", ")));
    }
    if capped {
        gaps.other.extend(cost_gap(a));
    }
    // Only `plan` promises something a custom agent can't keep (no edits);
    // under `edits`, its command line is what decides, as it always was.
    if !a.honors_autonomy() && req.autonomy == Autonomy::Plan {
        gaps.other.push(format!(
            "{brand} is a custom agent and gets no autonomy setting: it edits as its command line allows, not as autonomy {} says",
            req.autonomy.label()
        ));
    }
    if writes && req.autonomy == Autonomy::Plan && a.honors_autonomy() {
        gaps.other.push(
            "autonomy is plan (read-only), but the flow must write files (outputs or must_edit): the agent can't — use edits".into(),
        );
    }
    if req.tools.is_some() && !a.narrows_tools() {
        gaps.other.push(format!(
            "{} has no setting that limits its tools: it loads its full tool set, not just the flow's \"tools\"",
            a.display_name()
        ));
    }
    gaps
}

/// How a cost cap falls short for agent `a`: it can't be counted (no cost
/// reported), or it is only checked between steps. `None` for Claude Code.
pub(crate) fn cost_gap(a: &dyn crate::brands::Brand) -> Option<String> {
    let brand = a.id();
    if !a.reports_cost() {
        Some(format!(
            "--max-cost can't count {brand}'s steps (it reports no cost); they run uncapped"
        ))
    } else if !a.caps_cost_in_step() {
        Some(format!(
            "--max-cost is checked between {brand}'s steps only: a step always finishes, so a run can end over its cap"
        ))
    } else {
        None
    }
}

/// The [`capability_gaps`] of running `flow` on its own agent, for `auto
/// show`: folders as written (a relative one in the flow's work folder, or
/// here), skipping those with `{{placeholders}}`, and the flow's own cap.
pub fn flow_gaps(ws: &Workspace, flow: &Flow) -> Vec<String> {
    let requested = flow
        .brand
        .clone()
        .unwrap_or_else(|| ws.config.default_brand.clone());
    let adapter = crate::brands::find(&ws.config, &requested);
    let brand = adapter.as_ref().map_or(requested, |a| a.id().to_string());
    let autonomy = flow.autonomy.unwrap_or(ws.config.autonomy);
    let workdir = match &flow.workdir {
        Some(dir) => absolutize(&ws.home, &crate::config::expand_tilde(dir)),
        None => std::env::current_dir().unwrap_or_default(),
    };
    let req = AgentRequest {
        // `plan` gets none of them (see `plan`).
        allow_commands: if autonomy == Autonomy::Plan {
            Vec::new()
        } else {
            flow.allow_commands.clone()
        },
        autonomy,
        tools: flow.tools.clone(),
        read_only_dirs: flow
            .dirs
            .iter()
            .filter(|d| d.read_only && !d.path.contains("{{") && !d.path.trim().is_empty())
            .map(|d| absolutize(&workdir, &crate::config::expand_tilde(d.path.trim())))
            .collect(),
        ..AgentRequest::default()
    };
    let writes = !flow.outputs.is_empty() || flow.must_edit;
    let gaps = capability_gaps(
        adapter.as_deref(),
        &brand,
        &req,
        &workdir,
        writes,
        flow.max_cost.is_some(),
    );
    let mut out = gaps.read_only;
    if gaps.commands_unchecked {
        out.push(commands_reach_read_only(&req.allow_commands));
    }
    out.extend(gaps.other);
    out.extend(unchecked_edits(flow, autonomy, None));
    out
}

/// The warning for a flow whose agent can change files though nothing
/// tells whether it did its work: no `must_edit`, `outputs` or `check`
/// (nor `--check`, `extra_check`), so an agent that changed nothing, or
/// broke something, is reported ok. Chains judge links by their own, and
/// the built-in handover flows by `auto handover check`.
pub fn unchecked_edits(
    flow: &Flow,
    autonomy: Autonomy,
    extra_check: Option<&str>,
) -> Option<String> {
    let edits = flow
        .tools
        .as_ref()
        .is_none_or(|t| t.contains(&crate::catalog::Tool::Edit));
    let judged =
        flow.must_edit || !flow.outputs.is_empty() || flow.check.is_some() || extra_check.is_some();
    let builtin = flow.source.to_string_lossy().starts_with("builtin:");
    (edits && autonomy != Autonomy::Plan && !judged && !flow.is_chain() && !builtin).then(|| {
        format!(
            "flow '{}' can change files, but nothing checks its work (no \"must_edit\", \"outputs\" or \"check\"): \
             a run that changed nothing would be reported ok — add \"must_edit\": true if it edits its targets, \
             \"outputs\" for files it writes, or a \"check\" (\"autonomy\": \"plan\" for a read-only flow)",
            flow.name
        )
    })
}

/// The `allow_commands` warning for a flow with read-only folders.
pub(crate) fn commands_reach_read_only(allowed: &[String]) -> String {
    format!(
        "read-only folders are protected from the agent's file edits, not from the commands the flow allows ({}): one of those could still change them — keep allow_commands to read-only commands, or narrow them",
        allowed.join(", ")
    )
}

/// The tools a chain link loads so that every link starts with the same
/// tool definitions, the first thing a provider's prompt cache keys on: a
/// link that may not edit still loads the chain's edit tools, with every
/// edit refused (Claude Code: an `Edit(//**)` deny rule, which keeps the
/// definitions but refuses each use, in every permission mode), so the next
/// link reads the shared start of its context from the cache instead of
/// writing it again. Only when the link's own tools differ from the chain's
/// by `edit` alone: other tools can only be refused by removing them.
pub fn shared_tools(
    own: Option<&[crate::catalog::Tool]>,
    chain: Option<&[crate::catalog::Tool]>,
) -> Option<Vec<crate::catalog::Tool>> {
    use crate::catalog::Tool;
    let (own, chain) = (own?, chain?);
    let missing: Vec<&Tool> = chain.iter().filter(|t| !own.contains(t)).collect();
    let covers = own.iter().all(|t| chain.contains(t));
    (covers && missing == [&Tool::Edit]).then(|| chain.to_vec())
}

/// The union of the tools a chain's Claude Code links load, in canonical
/// order (`None` when one of them loads its agent's whole set, or none runs
/// on Claude Code). Only Claude Code links share tool definitions, so links
/// on other agents don't count. `brands`: each link's agent.
pub fn chain_tools(flows: &[&Flow], brands: &[String]) -> Option<Vec<crate::catalog::Tool>> {
    let mut all = Vec::new();
    let mut any = false;
    for (f, b) in flows.iter().zip(brands) {
        if b != "claude" {
            continue;
        }
        any = true;
        all.extend(f.tools.clone()?);
    }
    if !any {
        return None;
    }
    Some(
        crate::catalog::Tool::ALL
            .into_iter()
            .filter(|t| all.contains(t))
            .collect(),
    )
}
