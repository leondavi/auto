//! Body content of each tab: a selectable list on the left and a detail /
//! preview panel on the right. Every list records its rows in `app.hits`
//! so they can be clicked.

use std::path::Path;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};
use ratatui::Frame;

use super::app::{ago, run_vars, App};
use super::dialogs::dir_status;
use super::render::{record_rows, shorten};
use super::theme;
use crate::brands;
use crate::catalog::flow::{stem, VarDecl};
use crate::catalog::{Catalog, Flow, LinkRef, LinkSpec, LoadIssue, PromptRef};
use crate::compose::{self, RunOptions};
use crate::config::{Config, DirKind};
use crate::dirspec::DirSpec;
use crate::settings::{self, Kind, DIRS_GROUP};

/// Height of a two-line list item plus its spacer line.
const ITEM_HEIGHT: u16 = 3;

/// Split the body into list (left) and detail (right) areas.
pub(super) fn split(area: Rect, left_pct: u16) -> [Rect; 2] {
    Layout::horizontal([Constraint::Percentage(left_pct), Constraint::Min(20)])
        .spacing(1)
        .areas(area)
}

/// A two-line list item: bold name and a muted description.
fn item<'a>(name: &str, desc: &str, width: u16) -> ListItem<'a> {
    let max = width.saturating_sub(6) as usize;
    ListItem::new(Text::from(vec![
        Line::from(Span::styled(
            name.to_string(),
            theme::silver().add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(truncate(desc, max), theme::muted())),
        Line::from(""),
    ]))
}

/// Render the active tab's list into `area` and record its rows; `empty`
/// is shown when there are none.
pub(super) fn render_list(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    title: &str,
    items: Vec<ListItem<'static>>,
    empty: Vec<Line<'static>>,
) {
    app.hits.list = Some(area);
    if items.is_empty() {
        let width = area.width.saturating_sub(2);
        let lines: Vec<Line<'static>> = empty
            .iter()
            .flat_map(|l| super::wrap::hanging(l, width))
            .collect();
        frame.render_widget(Paragraph::new(lines).block(theme::panel(title, true)), area);
        return;
    }
    let count = items.len();
    let list = List::new(items)
        .block(theme::panel(title, true))
        .highlight_style(theme::selected())
        .highlight_symbol("▌ ");
    frame.render_stateful_widget(list, area, app.list_state());
    let rows: Vec<(u16, Option<usize>)> = (0..count).map(|i| (ITEM_HEIGHT, Some(i))).collect();
    let offset = app.list_state().offset();
    record_rows(&mut app.hits.items, area, offset, &rows);
}

/// An empty list's message: what is missing, then how to get some.
pub(super) fn empty_state(what: &str, how: &[&str]) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  ◇ ", theme::violet()),
            Span::styled(what.to_string(), theme::accent_light()),
        ]),
        Line::from(""),
    ];
    for h in how {
        lines.push(Line::styled(format!("    {h}"), theme::muted()));
    }
    lines
}

/// A scrollable text panel on the right; says when there is more below.
pub(super) fn render_detail(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    title: &str,
    lines: Vec<Line<'static>>,
) {
    app.hits.detail = Some(area);
    // Wrapped here rather than by the paragraph, so continued rows keep
    // their line's indent.
    let width = area.width.saturating_sub(2);
    let lines: Vec<Line<'static>> = lines
        .iter()
        .flat_map(|l| super::wrap::hanging(l, width))
        .collect();
    let height = area.height.saturating_sub(2);
    let max = (lines.len() as u16).saturating_sub(height);
    app.preview_scroll = app.preview_scroll.min(max);
    let scroll = app.preview_scroll;
    let para = Paragraph::new(lines)
        .block(theme::panel(title, false))
        .scroll((scroll, 0));
    frame.render_widget(para, area);
    // On the bottom border: more below (pgdn), or scrolled (pgup).
    let mark = match (scroll < max, scroll > 0) {
        (true, _) => " ↓ pgdn ",
        (false, true) => " ↑ pgup ",
        _ => return,
    };
    let w = mark.chars().count() as u16;
    if area.width > w + 4 && area.height > 2 {
        let at = Rect::new(area.right() - w - 2, area.bottom() - 1, w, 1);
        frame.render_widget(Paragraph::new(mark).style(theme::muted()), at);
    }
}

// ----- Flows -----------------------------------------------------------------

pub fn flows(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] = split(area, 36);
    let mut items: Vec<ListItem<'static>> = app
        .catalog
        .flows
        .iter()
        .map(|f| item(&f.name, &f.description, left.width))
        .collect();
    // Flow files that failed to load, after the flows: visible and fixable.
    items.extend(
        app.broken_flows()
            .iter()
            .map(|i| broken_item(&stem(&i.path), left.width)),
    );
    let empty = empty_state(
        "No flows yet",
        &[
            "Describe one on the Create tab and your agent drafts it,",
            "or run `auto init` for three starter flows.",
            "Flows in other folders: Settings › Directories.",
        ],
    );
    render_list(frame, app, left, "Flows", items, empty);

    if let Some(issue) = app.selected_broken_flow().cloned() {
        let lines = broken_lines(&issue);
        render_detail(frame, app, right, &stem(&issue.path), lines);
        return;
    }
    let Some(flow) = app.catalog.flows.get(app.selected()).cloned() else {
        render_detail(frame, app, right, "Details", vec![]);
        return;
    };
    if app.show_composed {
        let lines = composed_lines(app, &flow);
        render_detail(frame, app, right, "Composed prompt · p to close", lines);
    } else {
        let lines = flow_lines(app, &flow);
        render_detail(frame, app, right, &flow.name, lines);
    }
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
            truncate("✗ could not be loaded — e to fix", max),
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
        &shorten(&issue.path.display().to_string(), 60),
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
    kv(
        &mut lines,
        "autonomy",
        flow.autonomy.unwrap_or(app.ws.config.autonomy).label(),
    );
    kv(
        &mut lines,
        "source",
        &shorten(&flow.source.display().to_string(), 48),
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
        &shorten(&flow.source.display().to_string(), 48),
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

// ----- Prompts & Skills ------------------------------------------------------

pub fn prompts(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] = split(area, 36);
    let items = app
        .catalog
        .prompts
        .iter()
        .map(|p| item(&p.name, &p.description, left.width))
        .collect();
    let empty = empty_state(
        "No prompts yet",
        &[
            "A prompt is what a flow asks the agent to do.",
            "The Create tab drafts them with a flow; `auto new <name>` writes one to fill in.",
        ],
    );
    render_list(frame, app, left, "Prompts", items, empty);
    if let Some(p) = app.catalog.prompts.get(app.selected()).cloned() {
        let used_by = users(app, |f| {
            f.prompts
                .iter()
                .any(|r| matches!(r, PromptRef::Named(n) if *n == p.name))
        });
        let lines = document_lines(&p.path.display().to_string(), &used_by, &p.body);
        render_detail(frame, app, right, &p.name, lines);
    }
}

pub fn skills(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] = split(area, 36);
    let items = app
        .catalog
        .skills
        .iter()
        .map(|s| item(&s.name, &s.description, left.width))
        .collect();
    let empty = empty_state(
        "No skills yet",
        &[
            "A skill is know-how a flow gives the agent: a style guide, a checklist.",
            "The Create tab drafts them with a flow.",
        ],
    );
    render_list(frame, app, left, "Skills", items, empty);
    if let Some(s) = app.catalog.skills.get(app.selected()).cloned() {
        let used_by = users(app, |f| f.skills.contains(&s.name));
        let lines = document_lines(&s.path.display().to_string(), &used_by, &s.body);
        render_detail(frame, app, right, &s.name, lines);
    }
}

/// Names of flows matching `pred`.
fn users(app: &App, pred: impl Fn(&Flow) -> bool) -> Vec<String> {
    app.catalog
        .flows
        .iter()
        .filter(|f| pred(f))
        .map(|f| f.name.clone())
        .collect()
}

fn document_lines(path: &str, used_by: &[String], body: &str) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(" file     ", theme::muted()),
            Span::styled(shorten(path, 60), theme::text()),
        ]),
        Line::from(vec![
            Span::styled(" used by  ", theme::muted()),
            Span::styled(
                if used_by.is_empty() {
                    "—".to_string()
                } else {
                    used_by.join(", ")
                },
                theme::accent_light(),
            ),
        ]),
        Line::from(""),
    ];
    lines.extend(markdown_lines(body));
    lines
}

/// Light markdown styling: headings in the accent colour, bullets silver, code cyan.
fn markdown_lines(body: &str) -> Vec<Line<'static>> {
    let mut in_code = false;
    body.lines()
        .map(|raw| {
            let line = format!(" {raw}");
            if raw.trim_start().starts_with("```") {
                in_code = !in_code;
                return Line::from(Span::styled(line, theme::faint()));
            }
            let trimmed = raw.trim_start();
            let style = if in_code {
                theme::info()
            } else if raw.starts_with('#') {
                theme::accent()
            } else if trimmed.starts_with(['-', '*']) || trimmed.starts_with(char::is_numeric) {
                theme::silver()
            } else {
                theme::text()
            };
            Line::from(Span::styled(line, style))
        })
        .collect()
}

// ----- Brands ----------------------------------------------------------------

pub fn brands(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] = split(area, 58);
    let default = app.ws.config.default_brand.clone();

    let Some(scan) = app.scan.clone() else {
        const FRAMES: [&str; 4] = ["◐", "◓", "◑", "◒"];
        let spin = FRAMES[(app.scan_started.elapsed().as_millis() / 150 % 4) as usize];
        let msg = Paragraph::new(vec![
            Line::from(""),
            Line::from(vec![
                Span::styled(format!("  {spin} "), theme::accent()),
                Span::styled("Looking for agent CLIs…", theme::accent_light()),
            ]),
            Line::from(""),
            Line::styled(
                "    Claude Code, Copilot, Gemini, Codex and your own.",
                theme::muted(),
            ),
        ])
        .block(theme::panel("Brands", true));
        frame.render_widget(msg, left);
        render_detail(frame, app, right, "Details", brand_help());
        return;
    };

    let name_w = scan.iter().map(|d| d.name.len()).max().unwrap_or(0);
    let items: Vec<ListItem> = scan
        .iter()
        .map(|d| {
            let (dot, style) = if d.found() {
                ("●", theme::ok())
            } else {
                ("○", theme::faint())
            };
            let star = if d.id == default {
                Span::styled("  ★ default", theme::accent())
            } else {
                Span::raw("")
            };
            let status = if d.found() {
                truncate(d.version.as_deref().unwrap_or("installed"), 28)
            } else {
                "not found".to_string()
            };
            let name_style = if d.found() {
                theme::silver()
            } else {
                theme::muted()
            };
            ListItem::new(Text::from(vec![
                Line::from(vec![
                    Span::styled(format!("{dot} "), style),
                    Span::styled(
                        format!("{:<name_w$}", d.name),
                        name_style.add_modifier(Modifier::BOLD),
                    ),
                    star,
                ]),
                Line::from(Span::styled(format!("  {status}"), theme::muted())),
                Line::from(""),
            ]))
        })
        .collect();
    let title = if app.scanning() {
        "Brands · rescanning…"
    } else {
        "Brands"
    };
    let empty = empty_state("No agent CLIs known", &["Press r to look again."]);
    render_list(frame, app, left, title, items, empty);

    let mut lines = Vec::new();
    if let Some(d) = scan.get(app.selected()) {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!(" {}", d.name),
            theme::accent(),
        )));
        lines.push(Line::from(""));
        kv(&mut lines, "id", &d.id);
        kv(&mut lines, "binary", &d.binary);
        kv(
            &mut lines,
            "path",
            &d.path
                .as_ref()
                .map_or("—".to_string(), |p| p.display().to_string()),
        );
        kv(&mut lines, "version", d.version.as_deref().unwrap_or("—"));
        kv(
            &mut lines,
            "kind",
            if d.custom {
                "custom (template)"
            } else {
                "built-in adapter"
            },
        );
        let model = app
            .ws
            .config
            .brand(&d.id)
            .model
            .unwrap_or_else(|| "CLI default".into());
        kv(&mut lines, "model", &model);
        if let Some(brand) = brands::find(&app.ws.config, &d.id) {
            let yes_no = |b: bool| if b { "yes" } else { "no" };
            lines.push(Line::from(""));
            section(&mut lines, "Supports");
            // Gemini and Codex report tokens but no price.
            let usage = match (brand.supports_structured(), brand.reports_cost()) {
                (_, true) => "yes (tokens and cost in reports)",
                (true, false) => "tokens only (no cost, so --max-cost can't count it)",
                (false, false) => "no (nothing in reports; --max-cost can't count it)",
            };
            kv(&mut lines, "usage", usage);
            kv(
                &mut lines,
                "export",
                &format!(
                    "{} (native commands)",
                    yes_no(brand.native_layout().is_some())
                ),
            );
        }
        if d.id != app.ws.config.default_brand {
            lines.push(Line::from(""));
            lines.push(Line::styled(
                " Press enter to make this your default agent.",
                theme::muted(),
            ));
        }
    }
    lines.extend(brand_help());
    render_detail(frame, app, right, "Details", lines);
}

fn brand_help() -> Vec<Line<'static>> {
    vec![
        Line::from(""),
        Line::from(Span::styled(
            " Any agent CLI works: add it under \"custom_brands\" in auto.config.json.",
            theme::muted(),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled(" t ", theme::keycap()),
            Span::styled(
                " teach your agents to write auto flows (the auto-flows skill)",
                theme::muted(),
            ),
        ]),
    ]
}

// ----- Settings --------------------------------------------------------------

/// How many catalog entries were loaded from `dir`.
fn count_in(app: &App, kind: DirKind, dir: &Path) -> usize {
    match kind {
        DirKind::Flows => app
            .catalog
            .flows
            .iter()
            .filter(|f| f.source.starts_with(dir))
            .count(),
        DirKind::Prompts => app
            .catalog
            .prompts
            .iter()
            .filter(|p| p.path.starts_with(dir))
            .count(),
        DirKind::Skills => app
            .catalog
            .skills
            .iter()
            .filter(|s| s.path.starts_with(dir))
            .count(),
    }
}

pub fn settings(frame: &mut Frame, app: &mut App, area: Rect) {
    // The Directories settings come first in `app.settings`; they get their
    // own emphasised panel at the top, everything else a list below.
    let dir_count = app
        .settings
        .iter()
        .take_while(|s| s.group == DIRS_GROUP)
        .count();
    let dir_lines: u16 = app.settings[..dir_count]
        .iter()
        .map(|s| match s.kind {
            Kind::Dirs(kind) => app.ws.config.dirs(kind).len().max(1) as u16,
            _ => 1,
        })
        .sum();
    let dirs_height = (dir_lines + 3).min(area.height / 2).max(5);
    let [top, bottom] = Layout::vertical([Constraint::Length(dirs_height), Constraint::Min(5)])
        .spacing(1)
        .areas(area);
    let [left, right] = split(bottom, 62);
    let selected = app.selected();

    directories_panel(frame, app, top, dir_count, selected);
    other_settings(frame, app, left, dir_count, selected);
    app.hits.list = Some(top.union(left));
    about_panel(frame, app, right);
}

/// The emphasised Directories panel.
fn directories_panel(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    dir_count: usize,
    selected: usize,
) {
    let block =
        theme::feature_panel("DIRECTORIES — where auto finds your flows, prompts and skills");
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [list_area, hint] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);

    let label_w = 10;
    let mut items = Vec::new();
    let mut rows = Vec::new();
    for (i, s) in app.settings[..dir_count].iter().enumerate() {
        let Kind::Dirs(kind) = s.kind else { continue };
        let noun = kind.title().to_lowercase();
        let dirs = app.ws.config.dirs(kind).clone();
        let mut lines = Vec::new();
        for (j, d) in dirs.iter().enumerate() {
            let label = if j == 0 {
                format!("  {:<label_w$}", s.label)
            } else {
                " ".repeat(label_w + 2)
            };
            let mut spans = vec![Span::styled(label, theme::accent())];
            let count = count_in(app, kind, &app.ws.resolve(d));
            spans.extend(dir_status(&app.ws, d, count, &noun));
            lines.push(Line::from(spans));
        }
        if lines.is_empty() {
            lines.push(Line::from(vec![
                Span::styled(format!("  {:<label_w$}", s.label), theme::accent()),
                Span::styled("no folders — enter to add", theme::bad()),
            ]));
        }
        rows.push((lines.len() as u16, Some(i)));
        items.push(ListItem::new(Text::from(lines)));
    }
    let mut state = ListState::default().with_selected((selected < dir_count).then_some(selected));
    let list = List::new(items)
        .highlight_style(theme::selected())
        .highlight_symbol("▌");
    frame.render_stateful_widget(list, list_area, &mut state);
    // `record_rows` expects a bordered panel; widen by one cell on each side.
    let panel = Rect::new(
        list_area.x.saturating_sub(1),
        list_area.y.saturating_sub(1),
        list_area.width + 2,
        list_area.height + 2,
    );
    record_rows(&mut app.hits.items, panel, state.offset(), &rows);

    let mut spans = vec![
        Span::styled("  enter", theme::accent()),
        Span::styled(
            " manages the folders: add · remove · reorder",
            theme::muted(),
        ),
    ];
    // In a repository's home, say whether ~/.auto is searched too (where
    // it fits).
    if crate::config::user_home().is_some_and(|u| u != app.ws.home) {
        let (state, style) = if app.ws.config.include_user_home {
            ("+ ~/.auto is searched too", theme::ok())
        } else {
            ("~/.auto is not searched", theme::warn())
        };
        let more = [
            Span::styled("   ·   ", theme::faint()),
            Span::styled(state, style),
            Span::styled(" (General › Include ~/.auto)", theme::faint()),
        ];
        let used: usize = spans
            .iter()
            .chain(&more)
            .map(|s| s.content.chars().count())
            .sum();
        if used <= hint.width as usize {
            spans.extend(more);
        } else if used - more[2].content.chars().count() <= hint.width as usize {
            spans.extend(more.into_iter().take(2));
        }
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), hint);
}

/// Every other setting, grouped under headings.
fn other_settings(frame: &mut Frame, app: &mut App, area: Rect, dir_count: usize, selected: usize) {
    let label_w = app
        .settings
        .iter()
        .map(|s| s.label.len())
        .max()
        .unwrap_or(0)
        + 2;
    let value_w = (area.width as usize).saturating_sub(label_w + 8);

    let mut items = Vec::new();
    let mut rows = Vec::new();
    let mut display_sel = None;
    let mut group = String::new();
    for (i, s) in app.settings.iter().enumerate().skip(dir_count) {
        if s.group != group {
            group = s.group.clone();
            if !items.is_empty() {
                items.push(ListItem::new(""));
                rows.push((1, None));
            }
            items.push(ListItem::new(Line::from(Span::styled(
                format!(" {group}"),
                theme::accent(),
            ))));
            rows.push((1, None));
        }
        if i == selected {
            display_sel = Some(items.len());
        }
        let value = settings::get(&app.ws.config, &s.key).unwrap_or_default();
        let shown = display_value(&app.ws.config, &s.key, &value, &s.kind);
        let is_default = value == settings::get(&Config::default(), &s.key).unwrap_or_default();
        let value_style = if is_default {
            theme::muted()
        } else {
            theme::accent_light()
        };
        items.push(ListItem::new(Line::from(vec![
            Span::styled(format!("   {:<label_w$}", s.label), theme::text()),
            Span::styled(truncate(&shown, value_w), value_style),
        ])));
        rows.push((1, Some(i)));
    }
    let mut state = ListState::default().with_selected(display_sel);
    let list = List::new(items)
        .block(theme::panel("Settings", true))
        .highlight_style(theme::selected())
        .highlight_symbol("▌");
    frame.render_stateful_widget(list, area, &mut state);
    record_rows(&mut app.hits.items, area, state.offset(), &rows);
}

/// Explanation of the selected setting.
fn about_panel(frame: &mut Frame, app: &mut App, area: Rect) {
    let mut lines = vec![Line::from("")];
    if let Some(s) = app.current_setting().cloned() {
        lines.push(Line::from(Span::styled(
            format!(" {}", s.label),
            theme::accent(),
        )));
        lines.push(Line::from(Span::styled(
            format!(" {}", s.key),
            theme::faint(),
        )));
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!(" {}", s.help),
            theme::text(),
        )));
        lines.push(Line::from(""));
        if let Kind::Dirs(kind) = s.kind {
            let noun = kind.title().to_lowercase();
            for d in app.ws.config.dirs(kind).clone() {
                let resolved = app.ws.resolve(&d);
                let mut spans = vec![Span::raw("   ")];
                spans.extend(dir_status(
                    &app.ws,
                    &d,
                    count_in(app, kind, &resolved),
                    &noun,
                ));
                lines.push(Line::from(spans));
                lines.push(Line::from(Span::styled(
                    format!("     {}", resolved.display()),
                    theme::faint(),
                )));
            }
            lines.push(Line::from(""));
            kv(
                &mut lines,
                "default",
                &settings::get(&Config::default(), &s.key).unwrap_or_default(),
            );
        } else {
            let value = settings::get(&app.ws.config, &s.key).unwrap_or_default();
            let default = settings::get(&Config::default(), &s.key).unwrap_or_default();
            kv(
                &mut lines,
                "current",
                if value.is_empty() { "—" } else { &value },
            );
            kv(
                &mut lines,
                "default",
                if default.is_empty() { "—" } else { &default },
            );
            if let Kind::Choice(choices) = &s.kind {
                kv(&mut lines, "choices", &choices.join(" · "));
            }
        }
        lines.push(Line::from(""));
        let how = match s.kind {
            Kind::Choice(_) => " enter, space or click to cycle · d to restore",
            Kind::Text | Kind::Args => " enter or click to edit · d to restore",
            Kind::Dirs(_) => " enter or click to manage · d to restore",
        };
        lines.push(Line::from(Span::styled(how, theme::muted())));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(" s ", theme::keycap()),
        Span::styled(" save to auto.config.json", theme::muted()),
    ]));
    lines.push(Line::from(vec![
        Span::styled(" R ", theme::keycap()),
        Span::styled(" reset everything to defaults", theme::muted()),
    ]));
    let scroll = app.preview_scroll;
    app.preview_scroll = 0;
    render_detail(frame, app, area, "About", lines);
    app.preview_scroll = scroll;
}

/// What to show for a setting's value; empty brand fields show the default.
fn display_value(config: &Config, key: &str, value: &str, kind: &Kind) -> String {
    if !value.is_empty() {
        return if *kind == Kind::Args {
            format!("[{value}]")
        } else {
            value.to_string()
        };
    }
    let parts: Vec<&str> = key.split('.').collect();
    match parts.as_slice() {
        ["brands", id, "binary"] => brands::find(config, id).map_or("—".into(), |b| {
            format!("{} (default)", b.default_binary())
        }),
        ["brands", _, "model"] => "CLI default".into(),
        _ => "—".into(),
    }
}

// ----- small helpers ---------------------------------------------------------

/// A group's heading in a details pane.
pub(super) fn section(lines: &mut Vec<Line<'static>>, title: &str) {
    lines.push(Line::from(Span::styled(
        format!(" {title}"),
        theme::violet(),
    )));
}

fn bullet(lines: &mut Vec<Line<'static>>, name: &str, desc: &str, ok: bool) {
    let (mark, style) = if ok {
        ("✓", theme::ok())
    } else {
        ("✗", theme::bad())
    };
    lines.push(Line::from(vec![
        Span::styled(format!("   {mark} "), style),
        Span::styled(name.to_string(), theme::silver()),
        Span::styled(format!("  {desc}"), theme::muted()),
    ]));
}

pub(super) fn kv(lines: &mut Vec<Line<'static>>, key: &str, value: &str) {
    lines.push(Line::from(vec![
        Span::styled(format!("   {key:<10}"), theme::muted()),
        Span::styled(value.to_string(), theme::text()),
    ]));
}

/// `kv` for several values: the key on the first line only.
fn kv_list(lines: &mut Vec<Line<'static>>, key: &str, values: &[String]) {
    for (i, v) in values.iter().enumerate() {
        kv(lines, if i == 0 { key } else { "" }, v);
    }
}

fn block(lines: &mut Vec<Line<'static>>, title: &str, body: &str) {
    let edge = Style::new().fg(theme::CYAN);
    lines.push(Line::from(Span::styled(format!(" ┌─ {title}"), edge)));
    for l in body.lines() {
        lines.push(Line::from(vec![
            Span::styled(" │ ", edge),
            Span::styled(l.to_string(), theme::text()),
        ]));
    }
    lines.push(Line::from(Span::styled(" └─", edge)));
}

pub(super) fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}
