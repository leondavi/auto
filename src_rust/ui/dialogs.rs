//! Modal dialogs: text input, confirmation, help, the Run dialog with its
//! file browser, and the folder manager for the Directories settings.
//! Each records its area and buttons in [`Hits`] so the mouse works too.

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, List, ListItem, Paragraph, Wrap};
use ratatui::Frame;

use super::app::{Input, RunChoices};
use super::browser::{pretty_path, FileBrowser};
use super::dirs::DirEditor;
use super::mouse::{ctrl, key, Hits};
use super::render::{centered, record_rows, shorten};
use super::theme;
use crate::catalog::Flow;
use crate::config::Workspace;

/// A clickable button: (label, key it replays, is primary).
pub type Button<'a> = (&'a str, KeyEvent, bool);

/// Open a dialog frame of the given size; returns its inner area.
fn frame_dialog(frame: &mut Frame, hits: &mut Hits, title: &str, width: u16, height: u16) -> Rect {
    let area = centered(frame.area(), width, height);
    frame.render_widget(Clear, area);
    let block = theme::dialog(title);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    hits.dialog = Some(area);
    inner
}

/// Total width of a button row (labels are padded by one space each side,
/// buttons separated by one space).
fn buttons_width(list: &[Button]) -> u16 {
    let labels: usize = list.iter().map(|(l, _, _)| l.chars().count() + 2).sum();
    (labels + list.len().saturating_sub(1)) as u16
}

/// Right-aligned row of buttons; returns the width used.
fn buttons(frame: &mut Frame, hits: &mut Hits, area: Rect, list: &[Button]) -> u16 {
    let mut x = area.right();
    for (label, k, primary) in list.iter().rev() {
        let text = format!(" {label} ");
        let w = text.chars().count() as u16;
        if x < area.x + w {
            break;
        }
        x -= w;
        let rect = Rect::new(x, area.y, w, 1);
        let style = if *primary {
            theme::key()
        } else {
            theme::button()
        };
        frame.render_widget(Paragraph::new(text).style(style), rect);
        hits.buttons.push((rect, *k));
        x = x.saturating_sub(1);
    }
    area.right().saturating_sub(x)
}

/// Single-line text input dialog.
pub fn input(frame: &mut Frame, hits: &mut Hits, title: &str, help: &str, input: &Input) {
    input_with(frame, hits, title, help, input, ("Save", "Cancel"));
}

/// A text input whose enter / esc buttons say what they do.
pub fn input_with(
    frame: &mut Frame,
    hits: &mut Hits,
    title: &str,
    help: &str,
    input: &Input,
    (enter, esc): (&str, &str),
) {
    // Grow with the help text (wrapped at the dialog's inner width).
    let help_lines = (help.chars().count().div_ceil(66) as u16).clamp(2, 5);
    let inner = frame_dialog(frame, hits, title, 72, 7 + help_lines);
    let [help_area, field, _, keys] = Layout::vertical([
        Constraint::Length(help_lines),
        Constraint::Length(3),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(
        Paragraph::new(help)
            .style(theme::muted())
            .wrap(Wrap { trim: true }),
        help_area,
    );

    let field_block = theme::panel("", true);
    let field_inner = field_block.inner(field);
    frame.render_widget(field_block, field);
    // Scroll horizontally so the cursor is always visible.
    let width = field_inner.width.saturating_sub(1) as usize;
    let skip = input.cursor.saturating_sub(width);
    let visible: String = input.value.chars().skip(skip).take(width + 1).collect();
    frame.render_widget(
        Paragraph::new(visible).style(theme::champagne()),
        field_inner,
    );
    frame.set_cursor_position((field_inner.x + (input.cursor - skip) as u16, field_inner.y));

    frame.render_widget(Paragraph::new(" ctrl+u clear").style(theme::faint()), keys);
    buttons(
        frame,
        hits,
        keys,
        &[
            (enter, key(KeyCode::Enter), true),
            (esc, key(KeyCode::Esc), false),
        ],
    );
}

/// A question with buttons.
pub fn confirm(frame: &mut Frame, hits: &mut Hits, title: &str, question: &str, list: &[Button]) {
    // As wide as needed (within the screen); long questions wrap.
    let screen = frame.area().width.saturating_sub(4).max(20);
    let width = (question.chars().count() as u16 + 6)
        .max(buttons_width(list) + 6)
        .max(62)
        .min(screen);
    let text_width = width.saturating_sub(4).max(1) as usize;
    let lines = question.chars().count().div_ceil(text_width).max(1) as u16;
    let inner = frame_dialog(frame, hits, title, width, 6 + lines);
    let [_, q, _, row] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(lines),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(
        Paragraph::new(question)
            .style(theme::champagne())
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        q,
    );
    // Center the buttons: give them a slot exactly as wide as they are.
    let width = buttons_width(list).min(row.width);
    let slot = Rect::new(row.x + (row.width - width) / 2, row.y, width, 1);
    buttons(frame, hits, slot, list);
}

/// Key reference.
pub fn help(frame: &mut Frame, hits: &mut Hits) {
    let rows: &[(&str, &str)] = &[
        ("← → · tab · 1-6", "switch tabs (or click them)"),
        ("↑ ↓  or  j k", "move selection (or scroll the wheel)"),
        ("pgup / pgdn", "scroll the preview"),
        ("e", "open the selected file in $EDITOR"),
        ("s", "save settings"),
        ("R", "reset all settings to defaults"),
        ("", ""),
        ("Flows: enter", "run — pick targets in the file browser"),
        ("Flows: p / x", "composed-prompt preview / export to agents"),
        (
            "Run dialog: ctrl+b/e/j/v",
            "agent · one per file · parallel · variables",
        ),
        (
            "Create: type, then enter",
            "your agent drafts a flow; approve it",
        ),
        ("Brands: enter / r", "make default / rescan"),
        (
            "Settings: enter, space",
            "edit / cycle · folders open the manager",
        ),
        ("Settings: d", "restore one setting to default"),
        ("", ""),
        (
            "w",
            "web dashboard: every run, live (or click it, top right)",
        ),
        (
            "",
            "  start it in the background (4h) or while the UI is open",
        ),
        ("mouse", "click to select, click again to open"),
        ("q / esc", "quit"),
    ];
    let inner = frame_dialog(frame, hits, "Keys", 66, rows.len() as u16 + 4);
    let lines: Vec<Line> = std::iter::once(Line::from(""))
        .chain(rows.iter().map(|(k, v)| {
            Line::from(vec![
                Span::styled(format!("  {k:<24}"), theme::gold()),
                Span::styled(*v, theme::text()),
            ])
        }))
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

/// The Run dialog: targets summary, file browser, actions.
pub fn run(
    frame: &mut Frame,
    hits: &mut Hits,
    flow: &Flow,
    browser: &mut FileBrowser,
    choices: &RunChoices,
    default_brand: &str,
) {
    let area = frame.area();
    let inner = frame_dialog(
        frame,
        hits,
        &format!("Run · {}", flow.name),
        area.width.saturating_sub(8).clamp(40, 110),
        area.height.saturating_sub(4).clamp(12, 34),
    );
    let [targets, list_area, options, hint, row] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(4),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);

    run_options(frame, hits, options, flow, choices, default_brand);

    // Targets line: what will be passed as --path.
    let mut spans = vec![Span::styled(" Targets  ", theme::muted())];
    if browser.marked.is_empty() {
        let fallback = if flow.files.is_empty() {
            "none yet — mark files with space or click".to_string()
        } else {
            format!("none marked — flow defaults: {}", flow.files.join(", "))
        };
        spans.push(Span::styled(fallback, theme::faint()));
    } else {
        let names: Vec<String> = browser.marked.iter().map(|p| browser.display(p)).collect();
        spans.push(Span::styled(format!("{} ", names.len()), theme::gold()));
        spans.push(Span::styled(names.join(", "), theme::champagne()));
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans)).wrap(Wrap { trim: true }),
        targets,
    );

    browser_list(frame, hits, list_area, browser);

    let tip = if let Some(err) = &browser.error {
        Line::from(Span::styled(format!(" {err}"), theme::bad()))
    } else {
        Line::from(Span::styled(
            " type to filter or a path · space mark · enter open · ⌫ up · tab hidden · ctrl+u clear",
            theme::faint(),
        ))
    };
    frame.render_widget(Paragraph::new(tip), hint);
    // Short labels when the full ones wouldn't fit.
    let actions: Vec<Button> = if row.width >= 52 {
        vec![
            ("▶ Run  ctrl+r", ctrl('r'), true),
            ("Dry run  ctrl+d", ctrl('d'), false),
            ("Cancel  esc", key(KeyCode::Esc), false),
        ]
    } else {
        vec![
            ("▶ Run", ctrl('r'), true),
            ("Dry", ctrl('d'), false),
            ("Esc", key(KeyCode::Esc), false),
        ]
    };
    buttons(frame, hits, row, &actions);
}

/// The Run dialog's options row: agent, one-run-per-file, parallelism —
/// each a clickable chip that replays its shortcut.
fn run_options(
    frame: &mut Frame,
    hits: &mut Hits,
    area: Rect,
    flow: &Flow,
    choices: &RunChoices,
    default_brand: &str,
) {
    let agent = match (&choices.brand, &flow.brand) {
        (Some(b), _) => b.clone(),
        (None, Some(b)) => format!("{b} (flow)"),
        (None, None) => format!("{default_brand} (default)"),
    };
    let each = if choices.each {
        "one run per file"
    } else {
        "one run for all"
    };
    let jobs = if choices.each {
        format!("{} at a time", choices.jobs)
    } else {
        "—".into()
    };
    let mut chips = vec![
        (format!(" agent: {agent} "), ctrl('b'), "ctrl+b"),
        (format!(" {each} "), ctrl('e'), "ctrl+e"),
        (format!(" parallel: {jobs} "), ctrl('j'), "ctrl+j"),
    ];
    // Variables: what's set, or which required ones are still missing.
    let missing: Vec<&str> = flow
        .vars
        .iter()
        .filter(|v| {
            v.required && v.default.is_none() && !choices.vars.iter().any(|(k, _)| *k == v.name)
        })
        .map(|v| v.name.as_str())
        .collect();
    if !missing.is_empty() {
        chips.insert(
            0,
            (
                format!(" needs: {} ", missing.join(", ")),
                ctrl('v'),
                "ctrl+v",
            ),
        );
    } else if !choices.vars.is_empty() {
        let set: Vec<String> = choices
            .vars
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        chips.insert(
            0,
            (format!(" vars: {} ", set.join(" ")), ctrl('v'), "ctrl+v"),
        );
    } else if !flow.vars.is_empty() {
        chips.insert(0, (" vars ".to_string(), ctrl('v'), "ctrl+v"));
    }
    let mut x = area.x + 1;
    for (label, k, shortcut) in chips {
        let w = label.chars().count() as u16;
        let hint = format!(" {shortcut}  ");
        let hw = hint.chars().count() as u16;
        if x + w + hw > area.right() {
            break;
        }
        let rect = Rect::new(x, area.y, w, 1);
        let style = if label.starts_with(" needs:") {
            theme::warn_button()
        } else {
            theme::button()
        };
        frame.render_widget(Paragraph::new(label).style(style), rect);
        hits.buttons.push((rect, k));
        frame.render_widget(
            Paragraph::new(hint).style(theme::faint()),
            Rect::new(x + w, area.y, hw, 1),
        );
        x += w + hw;
    }
}

/// The browser listing inside a panel titled with the current folder.
fn browser_list(frame: &mut Frame, hits: &mut Hits, area: Rect, browser: &mut FileBrowser) {
    let mut title = shorten(
        &pretty_path(&browser.dir),
        area.width.saturating_sub(24) as usize,
    );
    if !browser.filter.is_empty() {
        title = format!("{title}  ·  filter: {}▏", browser.filter);
    }
    let items: Vec<ListItem> = browser
        .visible
        .iter()
        .map(|e| {
            let marked = browser.is_marked(&e.path);
            let check = if marked {
                Span::styled(" ● ", theme::gold())
            } else {
                Span::styled(" ○ ", theme::faint())
            };
            let check = if e.is_parent || browser.pick_dir {
                Span::raw("   ")
            } else {
                check
            };
            let (icon, name, style) = if e.is_parent {
                ("↰ ", "..".to_string(), theme::muted())
            } else if e.is_dir {
                (
                    "▸ ",
                    format!("{}/", e.name),
                    theme::champagne().add_modifier(Modifier::BOLD),
                )
            } else {
                (
                    "· ",
                    e.name.clone(),
                    if marked { theme::gold() } else { theme::text() },
                )
            };
            ListItem::new(Line::from(vec![
                check,
                Span::styled(icon, theme::muted()),
                Span::styled(name, style),
            ]))
        })
        .collect();
    let empty = items.is_empty();
    let list = List::new(items)
        .block(theme::panel(&title, true))
        .highlight_style(theme::selected())
        .highlight_symbol("▌");
    frame.render_stateful_widget(list, area, &mut browser.state);
    if empty {
        let msg = if browser.pick_dir {
            "  no sub-folders"
        } else {
            "  nothing matches"
        };
        let inner = Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), 1);
        frame.render_widget(Paragraph::new(msg).style(theme::faint()), inner);
    }
    hits.browser = Some(area);
    let rows: Vec<(u16, Option<usize>)> =
        (0..browser.visible.len()).map(|i| (1, Some(i))).collect();
    record_rows(&mut hits.browser_items, area, browser.state.offset(), &rows);
}

/// The folder manager for one of the Directories settings.
pub fn dirs(frame: &mut Frame, hits: &mut Hits, ws: &Workspace, editor: &mut DirEditor) {
    let area = frame.area();
    let title = format!("{} folders", editor.kind.title());
    let width = area.width.saturating_sub(8).clamp(40, 100);

    if let Some(picker) = editor.picker.as_mut() {
        let inner = frame_dialog(
            frame,
            hits,
            &format!("Add a {} folder", editor.kind.title().to_lowercase()),
            width,
            area.height.saturating_sub(4).clamp(12, 30),
        );
        let [head, list_area, hint, row] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(4),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(inner);
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(" Will add  ", theme::muted()),
                Span::styled(ws.storable(&picker.dir), theme::gold()),
            ])),
            head,
        );
        browser_list(frame, hits, list_area, picker);
        frame.render_widget(
            Paragraph::new(" enter/→ open · ⌫/← up · type to filter or a path · tab hidden")
                .style(theme::faint()),
            hint,
        );
        buttons(
            frame,
            hits,
            row,
            &[
                ("✓ Use this folder  ctrl+r", ctrl('r'), true),
                ("Back  esc", key(KeyCode::Esc), false),
            ],
        );
        return;
    }

    let height = (editor.dirs.len() as u16 + 9).clamp(10, area.height.saturating_sub(2).max(10));
    let inner = frame_dialog(frame, hits, &title, width, height);
    let [help_area, list_area, hint, row] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(
        Paragraph::new(
            " Searched top to bottom — the first folder wins when two define the same name.",
        )
        .style(theme::muted())
        .wrap(Wrap { trim: true }),
        help_area,
    );

    let items: Vec<ListItem> = editor
        .dirs
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let exists = ws.resolve(d).is_dir();
            let (mark, style) = if exists {
                ("✓", theme::ok())
            } else {
                ("✗", theme::bad())
            };
            let note = if exists { "" } else { "  (missing)" };
            ListItem::new(Line::from(vec![
                Span::styled(format!(" {}. ", i + 1), theme::faint()),
                Span::styled(format!("{mark} "), style),
                Span::styled(d.clone(), theme::champagne()),
                Span::styled(note, theme::faint()),
            ]))
        })
        .collect();
    let list = List::new(items)
        .block(theme::panel("Folders", true))
        .highlight_style(theme::selected())
        .highlight_symbol("▌");
    frame.render_stateful_widget(list, list_area, &mut editor.state);
    hits.browser = Some(list_area);
    let rows: Vec<(u16, Option<usize>)> = (0..editor.dirs.len()).map(|i| (1, Some(i))).collect();
    record_rows(
        &mut hits.browser_items,
        list_area,
        editor.state.offset(),
        &rows,
    );

    let tip = match &editor.error {
        Some(err) => Span::styled(format!(" {err}"), theme::bad()),
        None => Span::styled(
            " a add · d remove · shift+↑↓ or K/J reorder",
            theme::faint(),
        ),
    };
    frame.render_widget(Paragraph::new(Line::from(tip)), hint);
    buttons(
        frame,
        hits,
        row,
        &[
            ("+ Add", key(KeyCode::Char('a')), false),
            ("− Remove", key(KeyCode::Char('d')), false),
            ("↑", key(KeyCode::Char('K')), false),
            ("↓", key(KeyCode::Char('J')), false),
            ("✓ Save", key(KeyCode::Enter), true),
            ("Cancel", key(KeyCode::Esc), false),
        ],
    );
}

/// Text for the Directories panel: `✓ path  (n items)` per folder.
pub fn dir_status(ws: &Workspace, raw: &str, count: usize, noun: &str) -> Vec<Span<'static>> {
    let exists = ws.resolve(raw).is_dir();
    let (mark, style) = if exists {
        ("✓ ", theme::ok())
    } else {
        ("✗ ", theme::bad())
    };
    let detail = if exists {
        format!("  {count} {noun}")
    } else {
        "  missing".to_string()
    };
    vec![
        Span::styled(mark, style),
        Span::styled(raw.to_string(), theme::champagne()),
        Span::styled(detail, theme::muted()),
    ]
}
