//! `--dry-run`: the plan, the command lines and the folders a run would
//! use, and what its agents can't enforce, without running anything.

use super::*;

/// `--dry-run`: what each fallback agent can't do of what the run asks
/// (a real run plans a fallback only when it gets to it), each warning
/// prefixed with the agent's id.
pub fn fallback_gaps(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    base: &RunOptions,
    fallback: &[String],
) -> Vec<String> {
    let Ok(chain) = brand_chain(ws, flow, base, fallback) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for id in chain.iter().skip(1) {
        // As a real run plans a fallback agent: without the arguments
        // after `--`, which are the main agent's.
        let opts = RunOptions {
            brand: Some(id.clone()),
            passthrough: Vec::new(),
            ..base.clone()
        };
        if let Ok(plan) = compose::plan(ws, cat, flow, &opts) {
            for w in unenforced_warning(&plan).into_iter().chain(plan.gaps) {
                out.push(format!("if it falls back to {id}: {w}"));
            }
        }
    }
    out
}

/// The warning for a run without `--each` or `--batch` whose flow names
/// one target (`{{path}}`) though the run has several: the agent would be
/// told to work on the first and given the whole list besides.
pub fn one_target_warning(cat: &Catalog, flow: &Flow, plan: &Plan) -> Option<String> {
    let [first, rest @ ..] = plan.targets.as_slice() else {
        return None;
    };
    if rest.is_empty() {
        return None;
    }
    let prompts = crate::catalog::resolve_prompts(cat, flow).ok()?;
    let place = compose::names_one_target(flow, &prompts)?;
    Some(format!(
        "{place} of flow '{}' names one file ({{{{path}}}}), but this run has {} targets: {{{{path}}}} is only the first ({}) — \
         add --each to give each file its own agent",
        flow.name,
        plan.targets.len(),
        first.display()
    ))
}

/// "3 runs, one per file (--each)…": how a run with `--each` or `--batch`
/// splits into units, shown above the first unit's plan.
pub fn units_line(units: &[Vec<String>], batch: Option<u32>) -> String {
    let how = match batch {
        Some(n) => format!("of up to {n} files each (--batch {n})"),
        None => "one per file (--each)".to_string(),
    };
    let runs = match units.len() {
        1 => "1 run".to_string(),
        n => format!("{n} runs"),
    };
    let first = units.first().map(|u| u.join(", ")).unwrap_or_default();
    format!(
        "{runs} {how}, each with its own agent and checks; the plan below is the first: {first}"
    )
}

/// Print what would run without running it.
pub fn dry_run(ws: &Workspace, plan: &Plan) -> Result<()> {
    let commands = command_lines(ws, plan)?;
    let brand = brands::find(&ws.config, &plan.brand)
        .with_context(|| format!("unknown brand '{}'", plan.brand))?;
    term::plan_header(plan);
    if let Some(line) = folders_line(plan) {
        term::dim(&line);
    }
    for (i, step) in plan.steps.iter().enumerate() {
        term::step_banner(i + 1, plan.steps.len(), &step.label);
        term::dim(&format!("$ {}", commands[i]));
        if let Some(system) = &step.request.system {
            term::section("system / skills", system);
        }
        let req = live::dry_run_request(brand.as_ref(), plan, i, &step.request);
        term::section("prompt", &req.prompt);
    }
    Ok(())
}

/// `--dry-run --json`: the plan as data, so another launcher (an agent
/// handing a step to its own subagent, a CI script) can use exactly what
/// auto would send. `prompt` is the step's prompt as auto sends it
/// (everything the flow, its skills, variables, targets and any KAT
/// findings add, and what it says about live notes when the agent gets
/// them), the same text the plain `--dry-run` prints;
/// `command` is how auto itself would start the agent; `checks` are the
/// commands that must pass afterwards, placeholders filled in.
pub fn dry_run_json(ws: &Workspace, plan: &Plan, checks: &[String]) -> Result<serde_json::Value> {
    let brand = brands::find(&ws.config, &plan.brand)
        .with_context(|| format!("unknown brand '{}'", plan.brand))?;
    let settings = ws.config.brand(brand.id());
    let steps: Vec<serde_json::Value> = plan
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let req = live::dry_run_request(brand.as_ref(), plan, i, &s.request);
            let inv = brand.invocation(&req, &settings);
            serde_json::json!({
                "label": s.label,
                "model": s.request.model,
                "prompt": req.prompt,
                "system": s.request.system,
                "command": {
                    "program": inv.program,
                    "args": inv.args,
                    "env": inv.env.iter().cloned().collect::<std::collections::BTreeMap<_, _>>(),
                    "prompt_on_stdin": inv.stdin.is_some(),
                },
            })
        })
        .collect();
    Ok(serde_json::json!({
        "kind": "dry_run",
        "flow": plan.flow,
        "brand": plan.brand,
        "workdir": plan.workdir,
        "targets": plan.targets,
        "outputs": plan.outputs,
        "must_edit": plan.must_edit,
        "checks": checks.iter().map(|c| verify::render_shell(c, plan)).collect::<Vec<_>>(),
        "warnings": plan.warnings,
        "steps": steps,
    }))
}

/// The agent command line of each step (long arguments shortened).
pub fn command_lines(ws: &Workspace, plan: &Plan) -> Result<Vec<String>> {
    let brand = brands::find(&ws.config, &plan.brand)
        .with_context(|| format!("unknown brand '{}'", plan.brand))?;
    let settings = ws.config.brand(brand.id());
    Ok(plan
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let req = live::dry_run_request(brand.as_ref(), plan, i, &s.request);
            brand.invocation(&req, &settings).display(48)
        })
        .collect())
}

/// "folders: …": what the agent may use besides its work folder, in full,
/// and which folders it may only read (and whether its CLI enforces that).
pub fn folders_line(plan: &Plan) -> Option<String> {
    let req = &plan.steps.first()?.request;
    let mut parts = Vec::new();
    if !req.add_dirs.is_empty() {
        let list: Vec<String> = req
            .add_dirs
            .iter()
            .map(|d| d.display().to_string())
            .collect();
        parts.push(format!(
            "folders besides {}: {}",
            plan.workdir.display(),
            list.join(", ")
        ));
    }
    if !req.read_only_dirs.is_empty() {
        let list: Vec<String> = req
            .read_only_dirs
            .iter()
            .map(|d| {
                let how = if plan.skill_dirs.contains(d) {
                    "a skill's folder; the agent is told not to change it".to_string()
                } else if plan.unenforced.contains(d) {
                    format!(
                        "not enforced by {}; auto checks it after the step",
                        plan.brand
                    )
                } else if plan.commands_unchecked {
                    "file edits blocked; allowed commands aren't, so auto checks it after the step"
                        .to_string()
                } else {
                    "enforced".to_string()
                };
                format!("{} ({how})", d.display())
            })
            .collect();
        parts.push(format!("read-only: {}", list.join(", ")));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The warning for read-only folders the plan's agent can't fully keep
/// read-only (its CLI can't, or the flow's allowed commands could change
/// them), if there are any.
pub fn unenforced_warning(plan: &Plan) -> Option<String> {
    let req = &plan.steps.first()?.request;
    let mut parts = Vec::new();
    if !plan.unenforced.is_empty() {
        let list: Vec<String> = plan
            .unenforced
            .iter()
            .map(|d| d.display().to_string())
            .collect();
        parts.push(format!(
            "{} can't keep {} read-only — auto checks it after each step and fails the step if it changed",
            plan.brand,
            list.join(", ")
        ));
    }
    if plan.commands_unchecked {
        parts.push(compose::commands_reach_read_only(&req.allow_commands));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}
