//! The Flows tab: every flow (and flow files that failed to load), the
//! selected one's prompts, skills, run options, checks and access, a
//! chain's links, and the exact composed prompt (`p`).

use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::ListItem;
use ratatui::Frame;

use super::{
    block, bullet, empty_state, item, key_line, kv, kv_list, render_detail, render_list, section,
    split,
};
use crate::catalog::flow::{stem, VarDecl};
use crate::catalog::{Catalog, Flow, LinkRef, LinkSpec, LoadIssue, PromptRef};
use crate::compose::{self, RunOptions};
use crate::dirspec::DirSpec;
use crate::ui::app::{ago, run_vars, App};
use crate::ui::theme;
use crate::ui::wrap::{fit_head, fit_tail};

pub fn flows(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] = split(area, 36);
    let mut items: Vec<ListItem<'static>> = app
        .catalog
        .flows
        .iter()
        .map(|f| flow_item(app, f, left.width))
        .collect();
    // Flow files that failed to load, after the flows: visible and fixable.
    items.extend(
        app.broken_flows()
            .iter()
            .map(|i| broken_item(&stem(&i.path), left.width)),
    );
    let empty = empty_state(
        "No flows yet",
        &["Press n to describe one, or i to add three starter flows."],
    );
    render_list(frame, app, left, "Flows", items, empty);

    if let Some(issue) = app.selected_broken_flow().cloned() {
        let lines = broken_lines(&issue);
        render_detail(frame, app, right, &stem(&issue.path), lines);
        return;
    }
    let Some(flow) = app.catalog.flows.get(app.selected()).cloned() else {
        let lines = getting_started(&app.ws.config.default_brand);
        render_detail(frame, app, right, "Get started", lines);
        return;
    };
    if app.show_composed {
        let lines = cached_composed_lines(app, &flow);
        render_detail(frame, app, right, "Composed prompt · p to close", lines);
    } else {
        let lines = flow_lines(app, &flow);
        render_detail(frame, app, right, &flow.name, lines);
    }
}

/// A flow's row: its name with how its last run went on the right
/// ("✗ 3 h ago", or just the mark where the row is narrow), then its
/// description.
fn flow_item(app: &App, flow: &Flow, width: u16) -> ListItem<'static> {
    let Some(run) = app.history.latest(&flow.name) else {
        return item(&flow.name, &flow.description, width);
    };
    let room = width.saturating_sub(6) as usize;
    let now = crate::history::now_ms();
    let (mark, style) = crate::ui::runs::status_mark(run.status, now);
    let when = ago(run.started_at, now);
    let name_w = crate::ui::wrap::width(&flow.name);
    let tail = if name_w + 4 + when.chars().count() <= room {
        format!("{mark} {when}")
    } else {
        mark.to_string()
    };
    let name = fit_head(&flow.name, room.saturating_sub(tail.chars().count() + 2));
    let pad = room.saturating_sub(crate::ui::wrap::width(&name) + tail.chars().count());
    let (mark_part, when_part) = tail.split_at(mark.len());
    ListItem::new(Text::from(vec![
        Line::from(vec![
            Span::styled(name, theme::silver().add_modifier(Modifier::BOLD)),
            Span::raw(" ".repeat(pad)),
            Span::styled(mark_part.to_string(), style),
            Span::styled(when_part.to_string(), theme::faint()),
        ]),
        Line::from(Span::styled(
            fit_head(&flow.description, room),
            theme::muted(),
        )),
        Line::from(""),
    ]))
}

/// No flows yet: what a flow is, and a key for each way to get one.
fn getting_started(brand: &str) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(" Welcome to auto", theme::accent())),
        Line::from(""),
        Line::styled(
            " A flow is a job for your coding agent: what to ask, on which files, and how to check the result. Save it once, run it any time.",
            theme::text(),
        ),
        Line::from(""),
    ];
    section(&mut lines, "Start here");
    key_line(&mut lines, "n", &format!("describe one; {brand} drafts it"));
    key_line(&mut lines, "i", "add three starter flows");
    key_line(&mut lines, "7", "flows elsewhere? add their folder");
    lines.push(Line::from(""));
    lines.push(Line::styled(
        " Then enter runs the selected flow, and ? lists every key.",
        theme::muted(),
    ));
    lines
}

/// A list row for a flow file that could not be loaded.
fn broken_item<'a>(name: &str, width: u16) -> ListItem<'a> {
    let max = width.saturating_sub(6) as usize;
    ListItem::new(Text::from(vec![
        Line::from(Span::styled(
            name.to_string(),
            theme::bad().add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            fit_head("✗ could not be loaded — e to fix", max),
            theme::bad(),
        )),
        Line::from(""),
    ]))
}

/// Details of a flow file that could not be loaded: why, and how to fix it.
fn broken_lines(issue: &LoadIssue) -> Vec<Line<'static>> {
    // "parsing flow <path>: <why>": the path is shown on its own line.
    let prefix = format!("parsing flow {}: ", issue.path.display());
    let why = issue
        .message
        .strip_prefix(&prefix)
        .unwrap_or(&issue.message)
        .to_string();
    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            " ✗ This flow file could not be loaded, so it can't run.",
            theme::bad(),
        )),
        Line::from(""),
        Line::from(Span::styled(format!(" {why}"), theme::text())),
        Line::from(""),
    ];
    kv(
        &mut lines,
        "file",
        &fit_tail(&issue.path.display().to_string(), 60),
    );
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        " Press e to fix it in your editor; the list reloads when you close it.",
        theme::muted(),
    )));
    lines
}

fn flow_lines(app: &App, flow: &Flow) -> Vec<Line<'static>> {
    let cat = &app.catalog;
    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!(" {}", flow.description),
            theme::accent_light(),
        )),
        Line::from(""),
    ];
    if let Some(line) = last_run_line(app, flow) {
        lines.push(line);
        lines.push(Line::from(""));
    }

    if flow.is_chain() {
        chain_lines(app, flow, &mut lines);
        return lines;
    }

    section(&mut lines, "Prompts");
    for p in &flow.prompts {
        match p {
            PromptRef::Named(name) => {
                let found = cat.prompt(name);
                bullet(
                    &mut lines,
                    name,
                    found.map_or("missing", |p| p.description.as_str()),
                    found.is_some(),
                );
            }
            inline => bullet(&mut lines, &inline.label(), "inline prompt", true),
        }
    }

    lines.push(Line::from(""));
    section(&mut lines, "Skills");
    if flow.skills.is_empty() {
        lines.push(Line::from(Span::styled("   none", theme::faint())));
    }
    for s in &flow.skills {
        let found = cat.skill(s);
        bullet(
            &mut lines,
            s,
            found.map_or("missing", |k| k.description.as_str()),
            found.is_some(),
        );
    }

    lines.push(Line::from(""));
    section(&mut lines, "Run");
    let brand = flow
        .brand
        .clone()
        .unwrap_or_else(|| format!("{} (default)", app.ws.config.default_brand));
    let files = if flow.files.is_empty() {
        "choose when you run it (enter)".to_string()
    } else {
        flow.files.join(", ")
    };
    kv(&mut lines, "brand", &brand);
    kv(&mut lines, "model", flow.model.as_deref().unwrap_or("—"));
    kv(&mut lines, "files", &files);
    kv(
        &mut lines,
        "mode",
        &format!("{:?}", flow.mode).to_lowercase(),
    );
    let autonomy = flow.autonomy.unwrap_or(app.ws.config.autonomy);
    kv(
        &mut lines,
        "autonomy",
        &format!("{} · {}", autonomy.label(), autonomy.describe()),
    );
    kv(
        &mut lines,
        "source",
        &fit_tail(&flow.source.display().to_string(), 48),
    );

    vars_section(&mut lines, &run_vars(cat, flow));

    // What makes a run count as failed, shown only when the flow sets any.
    let mut checks = Vec::new();
    if !flow.outputs.is_empty() {
        checks.push(("outputs", flow.outputs.join(", ")));
    }
    if flow.must_edit {
        checks.push((
            "must edit",
            "yes — a run that changes no target fails".to_string(),
        ));
    }
    if let Some(c) = &flow.check {
        checks.push(("check", c.clone()));
    }
    if !checks.is_empty() {
        lines.push(Line::from(""));
        section(&mut lines, "Checks");
        for (k, v) in checks {
            kv(&mut lines, k, &v);
        }
    }

    // Automation defaults, shown only when the flow sets any.
    let mut auto_lines = Vec::new();
    if let Some(r) = flow.retries {
        auto_lines.push(("retries", r.to_string()));
    }
    if !flow.fallback.is_empty() {
        auto_lines.push(("fallback", flow.fallback.join(" → ")));
    }
    if let Some(t) = flow.timeout {
        auto_lines.push(("timeout", format!("{t}s per step")));
    }
    if let Some(c) = flow.max_cost {
        auto_lines.push(("max cost", format!("${c:.2} per run")));
    }
    if !auto_lines.is_empty() {
        lines.push(Line::from(""));
        section(&mut lines, "Automation");
        for (k, v) in auto_lines {
            kv(&mut lines, k, &v);
        }
    }

    access_section(&mut lines, &flow.dirs, &flow.allow_commands);
    gaps_section(&mut lines, &compose::flow_gaps(&app.ws, flow));

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(" Command  ", theme::muted()),
        Span::styled(run_command(cat, flow), theme::info()),
    ]));
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(" c ", theme::keycap()),
        Span::styled(
            " start a chain with this flow: other flows run after it, on what it hands over",
            theme::muted(),
        ),
    ]));
    lines
}

/// What the flow's agent can't do of what the flow asks (as `auto show`
/// and `--dry-run` say it), when there is anything.
fn gaps_section(lines: &mut Vec<Line<'static>>, gaps: &[String]) {
    if gaps.is_empty() {
        return;
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(" ! Heads-up", theme::warn())));
    for gap in gaps {
        lines.push(Line::from(vec![
            Span::styled("   · ", theme::warn()),
            Span::styled(gap.clone(), theme::text()),
        ]));
    }
}

/// "Last run  failed · 2 of 5 ok · 3 h ago · R to continue" (from the
/// history read when the tab was shown, never per frame).
fn last_run_line(app: &App, flow: &Flow) -> Option<Line<'static>> {
    let run = app.history.latest(&flow.name)?;
    let style = match run.status {
        crate::history::Status::Done => theme::ok(),
        crate::history::Status::Error => theme::bad(),
        crate::history::Status::Interrupted => theme::warn(),
        crate::history::Status::Running => theme::info(),
    };
    let mut spans = vec![
        Span::styled(" Last run  ", theme::muted()),
        Span::styled(run.status_word(), style),
        Span::styled(
            format!(
                " · {} of {} ok · {}",
                run.ok,
                run.total,
                ago(run.started_at, crate::history::now_ms())
            ),
            theme::text(),
        ),
    ];
    if run.resumable() {
        spans.push(Span::styled(" · ", theme::faint()));
        spans.push(Span::styled("R to continue", theme::accent()));
    }
    Some(Line::from(spans))
}

/// A chain's links (with each one's own options), its variables and limits.
fn chain_lines(app: &App, flow: &Flow, lines: &mut Vec<Line<'static>>) {
    let cat = &app.catalog;
    section(lines, "Chain");
    let links: Vec<LinkSpec> = flow.chain.iter().map(LinkRef::spec).collect();
    for (i, l) in links.iter().enumerate() {
        let target = cat.flow(&l.flow);
        let hands = match (target, links.get(i + 1)) {
            (Some(f), Some(next)) if f.outputs.is_empty() => {
                format!("passes the same files to {}", next.flow)
            }
            (Some(f), Some(next)) => {
                format!("passes {} to {}", f.outputs.join(", "), next.flow)
            }
            (Some(f), None) => f.description.clone(),
            (None, _) => "missing".to_string(),
        };
        bullet(
            lines,
            &format!("{}. {}", i + 1, l.flow),
            &hands,
            target.is_some_and(|f| !f.is_chain()),
        );
        // The link's own options, when it sets any.
        let mut own = Vec::new();
        if let Some(b) = &l.brand {
            own.push(format!("agent {b}"));
        }
        if let Some(m) = &l.model {
            own.push(format!("model {m}"));
        }
        own.extend(l.vars.iter().map(|(k, v)| format!("{k}={v}")));
        own.extend(l.dirs.iter().map(|d| format!("folder {d}")));
        if l.session == Some(crate::catalog::flow::LinkSession::Continue) && i > 0 {
            own.push(format!("continues link {i}'s conversation"));
        }
        match l.kat.as_ref().or(target.and_then(|f| f.kat.as_ref())) {
            Some(k) if k.enabled() => own.push("hands on checked findings".into()),
            _ => {}
        }
        if !own.is_empty() {
            lines.push(Line::from(Span::styled(
                format!("       {}", own.join(" · ")),
                theme::muted(),
            )));
        }
        if let Some(c) = &l.check {
            lines.push(Line::from(Span::styled(
                format!("       check: {c}"),
                theme::muted(),
            )));
        }
    }

    vars_section(lines, &run_vars(cat, flow));

    lines.push(Line::from(""));
    section(lines, "Run");
    if !flow.files.is_empty() {
        kv(lines, "files", &flow.files.join(", "));
    }
    if let Some(c) = flow.max_cost {
        kv(lines, "max cost", &format!("${c:.2} for the whole chain"));
    }
    kv(
        lines,
        "source",
        &fit_tail(&flow.source.display().to_string(), 48),
    );
    access_section(lines, &flow.dirs, &flow.allow_commands);

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(" Command  ", theme::muted()),
        Span::styled(run_command(cat, flow), theme::info()),
    ]));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        " enter runs the chain · auto checks each handover · auto resume continues a broken one",
        theme::muted(),
    )));
    lines.push(Line::from(vec![
        Span::styled(" c ", theme::keycap()),
        Span::styled(
            " edit this chain: links, and each link's agent, check, conversation or findings",
            theme::muted(),
        ),
    ]));
}

/// The variables a run takes, each saying whether it needs a value, has a
/// default, or is optional.
fn vars_section(lines: &mut Vec<Line<'static>>, vars: &[(VarDecl, bool)]) {
    if vars.is_empty() {
        return;
    }
    lines.push(Line::from(""));
    section(lines, "Variables");
    for (v, required) in vars {
        let need = match (&v.default, required) {
            (_, true) => "required".to_string(),
            (Some(d), false) => format!("default {d}"),
            (None, false) => "optional".to_string(),
        };
        let text = if v.description.is_empty() {
            need
        } else {
            format!("{need} · {}", v.description)
        };
        kv(lines, &v.name, &text);
    }
}

/// Folders the agent may use (read-only ones marked) and commands it may run.
fn access_section(lines: &mut Vec<Line<'static>>, dirs: &[DirSpec], commands: &[String]) {
    if dirs.is_empty() && commands.is_empty() {
        return;
    }
    lines.push(Line::from(""));
    section(lines, "Access");
    let dirs: Vec<String> = dirs.iter().map(DirSpec::to_string).collect();
    kv_list(lines, "folders", &dirs);
    kv_list(lines, "commands", commands);
}

/// The command that runs `flow` from a terminal: `--path` unless it has
/// default files, and a `--var` for each variable that needs a value.
pub fn run_command(cat: &Catalog, flow: &Flow) -> String {
    let mut cmd = format!("auto {}", flow.name);
    // A chain's first link falls back to that flow's own default files.
    let first_link_files = flow
        .chain
        .first()
        .and_then(|l| cat.flow(l.flow()))
        .is_some_and(|f| !f.files.is_empty());
    if flow.files.is_empty() && !first_link_files {
        cmd.push_str(" --path <file>");
    }
    for v in crate::chain::required_vars(flow, cat) {
        cmd.push_str(&format!(" --var {v}=<{v}>"));
    }
    cmd
}

/// What the composed preview depends on: the flow, the Run wizard's
/// choices it uses, and the settings.
#[derive(Debug, Clone, PartialEq)]
pub struct ComposedKey {
    flow: String,
    choices_flow: String,
    vars: Vec<(String, String)>,
    autonomy: Option<crate::config::Autonomy>,
    brand: Option<String>,
    config: crate::config::Config,
}

/// The composed preview, as last computed.
pub type ComposedCache = (ComposedKey, Vec<Line<'static>>);

#[cfg(test)]
thread_local! {
    /// How many times the preview was composed (tests: once, not per frame).
    pub static COMPOSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// [`composed_lines`], computed once per flow and choices: composing
/// globs and reads every target, far too slow to repeat on every frame
/// in a big tree. `app.reload()` drops the cache.
fn cached_composed_lines(app: &mut App, flow: &Flow) -> Vec<Line<'static>> {
    let c = &app.run_choices;
    let key = ComposedKey {
        flow: flow.name.clone(),
        choices_flow: c.flow.clone(),
        vars: c.vars.clone(),
        autonomy: c.autonomy,
        brand: c.brand.clone(),
        config: app.ws.config.clone(),
    };
    if let Some((k, lines)) = &app.composed {
        if *k == key {
            return lines.clone();
        }
    }
    #[cfg(test)]
    COMPOSED.with(|n| n.set(n.get() + 1));
    let lines = composed_lines(app, flow);
    app.composed = Some((key, lines.clone()));
    lines
}

/// The prompts the agent would receive. Variables nobody set yet show as
/// `<name>`, so a flow with required variables still previews; a chain
/// previews every link with that link's own options.
fn composed_lines(app: &App, flow: &Flow) -> Vec<Line<'static>> {
    let same_flow = app.run_choices.flow == flow.name;
    let mut given = if same_flow {
        app.run_choices.vars.clone()
    } else {
        Vec::new()
    };
    let autonomy = app.run_choices.autonomy.filter(|_| same_flow);
    let brand = app.run_choices.brand.clone();

    if !flow.is_chain() {
        // Preview with a placeholder target so `{{path}}` templates render.
        let opts = RunOptions {
            paths: if flow.files.is_empty() {
                vec!["<target>".into()]
            } else {
                vec![]
            },
            vars: with_placeholders(&app.catalog, flow, given),
            brand,
            autonomy,
            ..RunOptions::default()
        };
        return plan_lines(app, flow, &opts, None);
    }

    // A saved chain's variable defaults apply to every link, and so do
    // the values a run would need (shown as `<name>`).
    for v in &flow.vars {
        if let Some(d) = &v.default {
            if !given.iter().any(|(k, _)| *k == v.name) {
                given.push((v.name.clone(), d.clone()));
            }
        }
    }
    let given = with_placeholders(&app.catalog, flow, given);
    let links: Vec<LinkSpec> = flow.chain.iter().map(LinkRef::spec).collect();
    let mut lines = Vec::new();
    for (i, spec) in links.iter().enumerate() {
        let header = format!("Link {}/{} · {}", i + 1, links.len(), spec.flow);
        let Some(link) = app.catalog.flow(&spec.flow) else {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                format!(" {header}"),
                theme::accent(),
            )));
            lines.push(Line::from(Span::styled(
                format!("   ✗ no flow named '{}'", spec.flow),
                theme::bad(),
            )));
            continue;
        };
        if link.is_chain() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                format!(" {header}"),
                theme::accent(),
            )));
            lines.push(Line::from(Span::styled(
                "   a chain itself — select it to preview its links",
                theme::muted(),
            )));
            continue;
        }
        // The first link works on the chain's files (else its own
        // defaults, else a placeholder); later links on what's handed over.
        let paths = if i > 0 {
            vec![format!("<handed over by {}>", links[i - 1].flow)]
        } else if !flow.files.is_empty() {
            flow.files.clone()
        } else if link.files.is_empty() {
            vec!["<target>".into()]
        } else {
            vec![]
        };
        let mut vars: Vec<(String, String)> = given
            .iter()
            .filter(|(k, _)| !spec.vars.contains_key(k))
            .cloned()
            .collect();
        vars.extend(spec.vars.iter().map(|(k, v)| (k.clone(), v.clone())));
        let opts = RunOptions {
            literal: i > 0,
            paths,
            vars: with_placeholders(&app.catalog, link, vars),
            brand: brand.clone().or_else(|| spec.brand.clone()),
            model: spec.model.clone(),
            autonomy,
            ..RunOptions::default()
        };
        lines.extend(plan_lines(app, link, &opts, Some(&header)));
    }
    lines
}

/// `vars` plus a `<name>` stand-in for each required variable still unset.
fn with_placeholders(
    cat: &Catalog,
    flow: &Flow,
    mut vars: Vec<(String, String)>,
) -> Vec<(String, String)> {
    for (v, required) in run_vars(cat, flow) {
        if required && !vars.iter().any(|(k, _)| *k == v.name) {
            vars.push((v.name.clone(), format!("<{}>", v.name)));
        }
    }
    vars
}

/// The composed steps of one flow (a chain link has a `header`).
fn plan_lines(
    app: &App,
    flow: &Flow,
    opts: &RunOptions,
    header: Option<&str>,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if let Some(h) = header {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!(" {h}"),
            theme::accent().add_modifier(Modifier::UNDERLINED),
        )));
    }
    let plan = match compose::plan(&app.ws, &app.catalog, flow, opts) {
        Ok(plan) => plan,
        Err(e) => {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(format!(" ✗ {e:#}"), theme::bad())));
            return lines;
        }
    };
    for (i, step) in plan.steps.iter().enumerate() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!(
                " Step {}/{} · {} · via {}",
                i + 1,
                plan.steps.len(),
                step.label,
                plan.brand
            ),
            theme::accent(),
        )));
        if let Some(system) = &step.request.system {
            block(&mut lines, "system / skills", system);
        }
        block(&mut lines, "prompt", &step.request.prompt);
    }
    lines
}
