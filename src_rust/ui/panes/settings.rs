//! The Settings tab: the Directories panel on top, every other setting
//! grouped below, and what the selected one does.

use std::path::Path;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};
use ratatui::Frame;

use super::{kv, render_detail, split};
use crate::brands;
use crate::config::{Config, DirKind};
use crate::settings::{self, Kind, DIRS_GROUP};
use crate::ui::app::App;
use crate::ui::dialogs::dir_status;
use crate::ui::render::record_rows;
use crate::ui::theme;
use crate::ui::wrap::fit_head;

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
            Span::styled(fit_head(&shown, value_w), value_style),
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
