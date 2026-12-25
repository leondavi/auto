//! What a person approves before a timer starts: how many runs, how
//! often, for how long, the worst-case cost, each agent's autonomy and
//! tools, what each run gets (targets, variables, model, extra check,
//! note, arguments for the agent CLI), the folders, and warnings (an agent
//! whose cost isn't counted, runs that edit the folder you work in).

use super::create::Schedule;
use super::duration::show;
use super::lock::Used;
use crate::catalog::{Flow, Tool};
use crate::cli::FlowArgs;
use crate::config::{Autonomy, Workspace};
use crate::term;

/// The preview, and the warnings in it.
pub struct Preview {
    pub lines: Vec<String>,
    pub warnings: Vec<String>,
    /// Only a person at a terminal may approve it: some agent runs with
    /// `full` autonomy, or gets arguments for its CLI (`-- …`), which can
    /// widen what it may do in ways the flow doesn't show.
    pub needs_person: bool,
    /// How full the timer slots are (filled in by the caller).
    pub slots: Option<super::Slots>,
}

/// What the preview says about one flow's agent.
struct AgentLine {
    flow: String,
    brand: String,
    autonomy: Autonomy,
    tools: String,
    edits: bool,
}

fn agent_lines(ws: &Workspace, used: &[Used], a: &FlowArgs) -> Vec<AgentLine> {
    used.iter()
        .filter(|u| !u.flow.is_chain())
        .map(|u| {
            let f = u.flow;
            let autonomy = a.autonomy.or(f.autonomy).unwrap_or(ws.config.autonomy);
            let tools = match &f.tools {
                Some(t) => t.iter().map(|t| t.label()).collect::<Vec<_>>().join(", "),
                None => "all".to_string(),
            };
            let edits = autonomy != Autonomy::Plan
                && f.tools.as_ref().is_none_or(|t| t.contains(&Tool::Edit));
            // As a chain run decides: --brand, else the link's, else the flow's.
            let brand = a
                .brand
                .clone()
                .or_else(|| u.brand.clone())
                .or_else(|| f.brand.clone())
                .unwrap_or_else(|| ws.config.default_brand.clone());
            AgentLine {
                flow: f.name.clone(),
                brand,
                autonomy,
                tools,
                edits,
            }
        })
        .collect()
}

pub fn preview(ws: &Workspace, flow: &Flow, used: &[Used], a: &FlowArgs, s: &Schedule) -> Preview {
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut lines = vec![format!("a timer for `{}` in {}", flow.name, cwd.display())];
    let first = if s.delay_s == 0 {
        "now".to_string()
    } else {
        format!("in {}", show(s.delay_s))
    };
    lines.push(if s.times == 1 {
        format!(
            "runs:       once, {first}; ends within {}",
            show(s.lifetime_s)
        )
    } else {
        format!(
            "runs:       up to {}, {} apart (first {first}); ends within {}",
            s.times,
            show(s.every_s),
            show(s.lifetime_s)
        )
    });
    if let Some(c) = &s.if_cmd {
        lines.push(format!(
            "each tick:  runs the flow only when `{c}` passes (checked every {})",
            show(s.every_s)
        ));
    }
    let mut stops = Vec::new();
    if let Some(c) = &s.until {
        stops.push(format!("when `{c}` passes"));
    }
    if s.times > 1 {
        stops.push(format!("after {} failed runs in a row", s.max_failures));
    }
    stops.push(format!("at ${} spent", super::trim_usd(s.max_cost)));
    lines.push(format!("stops early: {}", stops.join(" · ")));
    lines.push(format!(
        "worst case: {} run{}, about ${} in total (checked before each agent step)",
        s.times,
        if s.times == 1 { "" } else { "s" },
        super::trim_usd(s.max_cost)
    ));
    let agents = agent_lines(ws, used, a);
    let mut warnings = Vec::new();
    if let Some(fit) = runs_that_fit(s).filter(|n| *n < s.times) {
        warnings.push(format!(
            "at most {fit} of its {} runs fit in its lifetime of {} ({} apart, each counted from the end of the last run): raise --for (at most {}) or lower --times",
            s.times,
            show(s.lifetime_s),
            show(s.every_s),
            show(super::MAX_LIFETIME)
        ));
    }
    for l in &agents {
        lines.push(format!(
            "agent:      {} → {} · autonomy {} · tools: {}",
            l.flow,
            l.brand,
            l.autonomy.label(),
            l.tools
        ));
        if let Some(gap) = crate::brands::find(&ws.config, &l.brand)
            .and_then(|b| crate::compose::cost_gap(b.as_ref()))
        {
            if !warnings.contains(&gap) {
                warnings.push(gap);
            }
        }
    }
    let mut given = Vec::new();
    if !a.paths.is_empty() {
        given.push(format!("targets {}", a.paths.join(", ")));
    }
    for (k, v) in &a.vars {
        given.push(format!("{k}={v}"));
    }
    if let Some(m) = &a.model {
        given.push(format!("model {m}"));
    }
    if let Some(c) = &a.check {
        given.push(format!("check `{c}`"));
    }
    if let Some(n) = &a.note {
        given.push(format!("note \"{n}\""));
    }
    if !given.is_empty() {
        lines.push(format!("each run:   {}", given.join(" · ")));
    }
    if !a.passthrough.is_empty() {
        lines.push(format!(
            "agent CLI:  {} (a person must approve these in a terminal)",
            a.passthrough.join(" ")
        ));
    }
    if !flow.dirs.is_empty() || !a.dirs.is_empty() || !a.read_dirs.is_empty() {
        let mut dirs: Vec<String> = flow.dirs.iter().map(|d| d.path.clone()).collect();
        dirs.extend(a.dirs.iter().cloned());
        dirs.extend(a.read_dirs.iter().map(|d| format!("{d} (read-only)")));
        lines.push(format!("folders:    {}", dirs.join(", ")));
    }
    if agents.iter().any(|l| l.edits) {
        warnings.push(format!(
            "its runs may edit files in {} while you work there too; run it on a git worktree, or use a flow that only reads",
            cwd.display()
        ));
    }
    Preview {
        lines,
        warnings,
        needs_person: !a.passthrough.is_empty()
            || agents.iter().any(|l| l.autonomy == Autonomy::Full),
        slots: None,
    }
}

/// How many runs can start within the lifetime at most (runs that took no
/// time at all), when they are spaced out (`--every`).
pub fn runs_that_fit(s: &Schedule) -> Option<u32> {
    if s.every_s == 0 {
        return None;
    }
    let room = s.lifetime_s.saturating_sub(s.delay_s);
    Some(u32::try_from(room.div_ceil(s.every_s)).unwrap_or(u32::MAX))
}

pub fn print(p: &Preview) {
    for (i, l) in p.lines.iter().enumerate() {
        if i == 0 {
            eprintln!("{} {}", term::accent("◆"), term::silver(l));
        } else {
            eprintln!("  {l}");
        }
    }
    for w in &p.warnings {
        term::warn(w);
    }
}
