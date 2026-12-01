//! Body content of each tab: a selectable list on the left and a detail /
//! preview panel on the right. Every list records its rows in `app.hits`
//! so they can be clicked.

use std::path::Path;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

use super::app::App;
use super::dialogs::dir_status;
use super::render::{record_rows, shorten};
use super::theme;
use crate::brands;
use crate::catalog::{Flow, PromptRef};
use crate::compose::{self, RunOptions};
use crate::config::{Config, DirKind};
use crate::settings::{self, Kind, DIRS_GROUP};

/// Height of a two-line list item plus its spacer line.
const ITEM_HEIGHT: u16 = 3;

/// Split the body into list (left) and detail (right) areas.
fn split(area: Rect, left_pct: u16) -> [Rect; 2] {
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

/// Render the active tab's list into `area` and record its rows.
fn render_list(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    title: &str,
    items: Vec<ListItem<'static>>,
) {
    app.hits.list = Some(area);
    if items.is_empty() {
        let empty = Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled("  Nothing here yet.", theme::muted())),
            Line::from(Span::styled(
                "  Run `auto init` for starters, or add folders in Settings.",
                theme::faint(),
            )),
        ])
        .wrap(Wrap { trim: false })
        .block(theme::panel(title, true));
        frame.render_widget(empty, area);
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

/// A scrollable text panel on the right.
fn render_detail(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    title: &str,
    lines: Vec<Line<'static>>,
) {
    app.hits.detail = Some(area);
    let para = Paragraph::new(lines)
        .block(theme::panel(title, false))
        .wrap(Wrap { trim: false })
        .scroll((app.preview_scroll, 0));
    frame.render_widget(para, area);
}

// ----- Flows -----------------------------------------------------------------

pub fn flows(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] = split(area, 36);
    let items = app
        .catalog
        .flows
        .iter()
        .map(|f| item(&f.name, &f.description, left.width))
        .collect();
    render_list(frame, app, left, "Flows", items);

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

fn flow_lines(app: &App, flow: &Flow) -> Vec<Line<'static>> {
    let cat = &app.catalog;
    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!(" {}", flow.description),
            theme::champagne(),
        )),
        Line::from(""),
    ];

    if flow.is_chain() {
        section(&mut lines, "Chain");
        let links: Vec<_> = flow
            .chain
            .iter()
            .map(crate::catalog::LinkRef::spec)
            .collect();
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
                &mut lines,
                &format!("{}. {}", i + 1, l.flow),
                &hands,
                target.is_some_and(|f| !f.is_chain()),
            );
            if let Some(c) = &l.check {
                lines.push(Line::from(Span::styled(
                    format!("       check: {c}"),
                    theme::muted(),
                )));
            }
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            " enter runs the chain · auto checks each handover · auto resume continues a broken one",
            theme::muted(),
        )));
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

    section(&mut lines, "Run");
    let brand = flow
        .brand
        .clone()
        .unwrap_or_else(|| format!("{} (default)", app.ws.config.default_brand));
    let files = if flow.files.is_empty() {
        "pick in the browser (enter)".to_string()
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
    if let Some(c) = &flow.check {
        auto_lines.push(("check", c.clone()));
    }
    if !auto_lines.is_empty() {
        lines.push(Line::from(""));
        section(&mut lines, "Automation");
        for (k, v) in auto_lines {
            kv(&mut lines, k, &v);
        }
    }

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(" Command  ", theme::muted()),
        Span::styled(format!("auto {} --path <file>", flow.name), theme::gold()),
    ]));
    lines
}

fn composed_lines(app: &App, flow: &Flow) -> Vec<Line<'static>> {
    // Preview with a placeholder target so `{{path}}` templates render.
    let opts = RunOptions {
        paths: if flow.files.is_empty() {
            vec!["<target>".into()]
        } else {
            vec![]
        },
        ..RunOptions::default()
    };
    let plan = match compose::plan(&app.ws, &app.catalog, flow, &opts) {
        Ok(plan) => plan,
        Err(e) => {
            return vec![
                Line::from(""),
                Line::from(Span::styled(format!(" ✗ {e:#}"), theme::bad())),
            ]
        }
    };
    let mut lines = Vec::new();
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
            theme::gold(),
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
    render_list(frame, app, left, "Prompts", items);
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
    render_list(frame, app, left, "Skills", items);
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
                theme::champagne(),
            ),
        ]),
        Line::from(Span::styled(" ─".repeat(30), theme::faint())),
    ];
    lines.extend(markdown_lines(body));
    lines
}

/// Light markdown styling: headings gold, bullets silver, code blue.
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
                theme::gold()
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
        let dots = ".".repeat(1 + (app.scan_started.elapsed().as_millis() / 300 % 3) as usize);
        let msg = Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled(
                format!("  Scanning for agent CLIs{dots}"),
                theme::champagne(),
            )),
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
                Span::styled("  ★ default", theme::gold())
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
    render_list(frame, app, left, title, items);

    let mut lines = Vec::new();
    if let Some(d) = scan.get(app.selected()) {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!(" {}", d.name),
            theme::gold(),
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
            kv(
                &mut lines,
                "usage",
                &format!(
                    "{} (tokens / cost in reports)",
                    yes_no(brand.supports_structured())
                ),
            );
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
            " Any agent CLI works: add it under",
            theme::muted(),
        )),
        Line::from(Span::styled(
            " \"custom_brands\" in auto.config.json.",
            theme::muted(),
        )),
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
            let mut spans = vec![Span::styled(label, theme::gold())];
            let count = count_in(app, kind, &app.ws.resolve(d));
            spans.extend(dir_status(&app.ws, d, count, &noun));
            lines.push(Line::from(spans));
        }
        if lines.is_empty() {
            lines.push(Line::from(vec![
                Span::styled(format!("  {:<label_w$}", s.label), theme::gold()),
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
        Span::styled("  enter", theme::gold()),
        Span::styled(
            " or click to manage folders — add · remove · reorder",
            theme::muted(),
        ),
    ];
    // In a repository's home, say whether ~/.auto is searched too.
    if crate::config::user_home().is_some_and(|u| u != app.ws.home) {
        let (state, style) = if app.ws.config.include_user_home {
            ("+ ~/.auto is searched too", theme::ok())
        } else {
            ("~/.auto is not searched", theme::warn())
        };
        spans.push(Span::styled("   ·   ", theme::faint()));
        spans.push(Span::styled(state, style));
        spans.push(Span::styled(" (General › Include ~/.auto)", theme::faint()));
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
                theme::gold(),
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
            theme::champagne()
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
            theme::gold(),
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
    lines.push(Line::from(Span::styled(" ─".repeat(18), theme::faint())));
    lines.push(Line::from(vec![
        Span::styled(" s ", theme::key()),
        Span::styled(" save to auto.config.json", theme::muted()),
    ]));
    lines.push(Line::from(vec![
        Span::styled(" R ", theme::key()),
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

fn section(lines: &mut Vec<Line<'static>>, title: &str) {
    lines.push(Line::from(Span::styled(format!(" {title}"), theme::gold())));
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

fn kv(lines: &mut Vec<Line<'static>>, key: &str, value: &str) {
    lines.push(Line::from(vec![
        Span::styled(format!("   {key:<10}"), theme::muted()),
        Span::styled(value.to_string(), theme::text()),
    ]));
}

fn block(lines: &mut Vec<Line<'static>>, title: &str, body: &str) {
    let edge = Style::new().fg(theme::BLUE);
    lines.push(Line::from(Span::styled(format!(" ┌─ {title}"), edge)));
    for l in body.lines() {
        lines.push(Line::from(vec![
            Span::styled(" │ ", edge),
            Span::styled(l.to_string(), theme::text()),
        ]));
    }
    lines.push(Line::from(Span::styled(" └─", edge)));
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}
