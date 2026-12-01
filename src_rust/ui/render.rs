//! Frame layout: header, tab bar, body and status bar. Per-tab body content
//! is drawn by [`super::panes`], modal dialogs by [`super::dialogs`].
//! While drawing, clickable regions are recorded in `app.hits`.

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Margin, Rect};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use super::app::{App, Mode, Tab, ToastKind};
use super::mouse::key;
use super::{create, dialogs, panes, theme};

/// Draw one full frame.
pub fn draw(frame: &mut Frame, app: &mut App) {
    app.hits.clear();
    let area = frame.area();
    frame.render_widget(Block::new().style(theme::base()), area);

    let [header, tabs, body, status] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(2),
        Constraint::Min(5),
        Constraint::Length(1),
    ])
    .areas(area);

    draw_header(frame, app, header);
    draw_dashboard_chip(frame, app, header);
    draw_tabs(frame, app, tabs);
    let body = body.inner(Margin {
        horizontal: 1,
        vertical: 0,
    });
    match app.tab {
        Tab::Flows => panes::flows(frame, app, body),
        Tab::Create => create::draw(frame, app, body),
        Tab::Prompts => panes::prompts(frame, app, body),
        Tab::Skills => panes::skills(frame, app, body),
        Tab::Brands => panes::brands(frame, app, body),
        Tab::Settings => panes::settings(frame, app, body),
    }
    draw_status(frame, app, status);

    // Take the mode out so dialogs can borrow it mutably next to `app`.
    let mut mode = std::mem::replace(&mut app.mode, Mode::Normal);
    match &mut mode {
        Mode::Normal => {}
        Mode::EditSetting(input) => {
            let (title, help) = app.current_setting().map_or_else(
                || ("Edit".to_string(), String::new()),
                |s| (format!("Edit · {}", s.key), s.help.clone()),
            );
            dialogs::input(frame, &mut app.hits, &title, &help, input);
        }
        Mode::LaunchFlow(browser) => {
            if let Some(flow) = app.catalog.flows.get(app.selected()) {
                dialogs::run(
                    frame,
                    &mut app.hits,
                    flow,
                    browser,
                    &app.run_choices,
                    &app.ws.config.default_brand,
                );
            }
        }
        Mode::RunVars(browser, input) => {
            if let Some(flow) = app.catalog.flows.get(app.selected()) {
                dialogs::run(
                    frame,
                    &mut app.hits,
                    flow,
                    browser,
                    &app.run_choices,
                    &app.ws.config.default_brand,
                );
                let declared: Vec<String> = flow
                    .vars
                    .iter()
                    .map(|v| {
                        let need = if v.required && v.default.is_none() {
                            " (required)"
                        } else {
                            ""
                        };
                        let desc = if v.description.is_empty() {
                            String::new()
                        } else {
                            format!(": {}", v.description)
                        };
                        format!("{}{need}{desc}", v.name)
                    })
                    .collect();
                let help = if declared.is_empty() {
                    "key=value pairs, space-separated; quote values with spaces".to_string()
                } else {
                    format!("{} — e.g. {}=…", declared.join(" · "), flow.vars[0].name)
                };
                hits_reset_for_overlay(&mut app.hits);
                dialogs::input(
                    frame,
                    &mut app.hits,
                    &format!("Variables · {}", flow.name),
                    &help,
                    input,
                );
            }
        }
        Mode::EditDirs(editor) => dialogs::dirs(frame, &mut app.hits, &app.ws, editor),
        Mode::ConfirmReset => dialogs::confirm(
            frame,
            &mut app.hits,
            "Reset to defaults",
            "Restore every setting to its default value and save?",
            &[
                ("Reset", key(KeyCode::Char('y')), true),
                ("Cancel", key(KeyCode::Esc), false),
            ],
        ),
        Mode::ConfirmQuit => {
            let both = app.dirty() && app.create.has_unsaved_proposal();
            let (question, buttons): (&str, &[dialogs::Button]) = if app.dirty() {
                (
                    if both {
                        "Unsaved settings, and an unsaved flow on the Create tab. Quit anyway?"
                    } else {
                        "You have unsaved settings. Quit anyway?"
                    },
                    &[
                        ("Save & quit", key(KeyCode::Char('s')), true),
                        ("Quit", key(KeyCode::Char('y')), false),
                        ("Stay", key(KeyCode::Esc), false),
                    ],
                )
            } else {
                (
                    "Your flow on the Create tab is not saved. Quit anyway?",
                    &[
                        ("Quit", key(KeyCode::Char('y')), false),
                        ("Stay", key(KeyCode::Esc), true),
                    ],
                )
            };
            dialogs::confirm(frame, &mut app.hits, "Unsaved changes", question, buttons)
        }
        Mode::DashboardStart => dialogs::confirm(
            frame,
            &mut app.hits,
            "Web dashboard",
            "Watch every run live in your browser. Keep it running in the background (up to 4 hours, even after you quit), or only while auto ui is open?",
            &[
                ("While open  enter", key(KeyCode::Enter), true),
                ("In background  b", key(KeyCode::Char('b')), false),
                ("Cancel  esc", key(KeyCode::Esc), false),
            ],
        ),
        Mode::DashboardRunning(info) => {
            let question = format!(
                "The dashboard is running in the background at {} and stops by itself in {}.",
                info.url,
                info.remaining()
            );
            dialogs::confirm(
                frame,
                &mut app.hits,
                "Web dashboard",
                &question,
                &[
                    ("Open  enter", key(KeyCode::Enter), true),
                    ("Stop it  s", key(KeyCode::Char('s')), false),
                    ("Cancel  esc", key(KeyCode::Esc), false),
                ],
            )
        }
        Mode::ConfirmExport(flow) => {
            let question = format!(
                "Write {flow} as a native command for Claude Code, Copilot, Gemini and Codex?"
            );
            dialogs::confirm(
                frame,
                &mut app.hits,
                "Export to your agents",
                &question,
                &[
                    ("This project  p", key(KeyCode::Char('p')), true),
                    ("All my projects  u", key(KeyCode::Char('u')), false),
                    ("Cancel  esc", key(KeyCode::Esc), false),
                ],
            )
        }
        Mode::ConfirmCreateHome => {
            let question = format!(
                "auto keeps your flows, prompts and skills in {}. Create it now, with three starter flows to try?",
                super::browser::pretty_path(&app.ws.home)
            );
            dialogs::confirm(
                frame,
                &mut app.hits,
                "Welcome to auto",
                &question,
                &[
                    ("Create  y", key(KeyCode::Char('y')), true),
                    ("Not now  n", key(KeyCode::Char('n')), false),
                ],
            )
        }
        Mode::ChooseHome(input) => {
            let help = format!(
                "Where should auto keep your flows, prompts and skills? Enter creates this folder with three starter flows. Esc keeps using {}.",
                app.ws.home.display()
            );
            dialogs::input_with(
                frame,
                &mut app.hits,
                "Welcome to auto",
                &help,
                input,
                ("Create", "Use this folder"),
            );
        }
        Mode::Help => dialogs::help(frame, &mut app.hits),
    }
    app.mode = mode;
}

fn draw_header(frame: &mut Frame, app: &App, area: Rect) {
    let [left, right] =
        Layout::horizontal([Constraint::Min(30), Constraint::Length(48)]).areas(area);
    let logo = Text::from(vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  ◆ ", theme::gold()),
            Span::styled("a u t o", theme::gold()),
            Span::styled(concat!(" v", env!("AUTO_VERSION")), theme::faint()),
            // The slogan only where it fits beside the status chip.
            Span::styled(
                if area.width >= 110 {
                    "   Set the route once. auto drives the distance."
                } else {
                    ""
                },
                theme::muted(),
            ),
        ]),
    ]);
    frame.render_widget(Paragraph::new(logo), left);

    let brand = &app.ws.config.default_brand;
    let installed = app
        .scan
        .as_ref()
        .and_then(|s| s.iter().find(|d| &d.id == brand))
        .map(|d| d.found());
    let (dot, dot_style) = match installed {
        Some(true) => ("●", theme::ok()),
        Some(false) => ("●", theme::bad()),
        None => ("○", theme::muted()),
    };
    let chip = Text::from(vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(dot, dot_style),
            Span::styled(format!(" {brand}"), theme::champagne()),
            Span::styled("  ·  ", theme::faint()),
            Span::styled(app.ws.config.autonomy.label(), theme::silver()),
            Span::styled("  ·  ", theme::faint()),
            Span::styled(
                shorten(&app.ws.home.display().to_string(), 22),
                theme::muted(),
            ),
            Span::raw("  "),
        ]),
    ])
    .alignment(Alignment::Right);
    frame.render_widget(Paragraph::new(chip), right);
}

fn draw_tabs(frame: &mut Frame, app: &mut App, area: Rect) {
    let mut top = vec![Span::raw("  ")];
    let mut bottom = vec![Span::raw("  ")];
    let mut x = area.x + 2;
    for (i, tab) in Tab::ALL.iter().enumerate() {
        let count = match tab {
            Tab::Flows => Some(app.catalog.flows.len()),
            Tab::Prompts => Some(app.catalog.prompts.len()),
            Tab::Skills => Some(app.catalog.skills.len()),
            _ => None,
        };
        let label = match count {
            Some(n) if area.width >= 80 => format!(" {} {} {n} ", i + 1, tab.title()),
            Some(_) => format!(" {} {} ", i + 1, tab.title()),
            None => format!(" {} {} ", i + 1, tab.title()),
        };
        let width = label.chars().count();
        let active = *tab == app.tab;
        let (text_style, rule, rule_style) = if active {
            (theme::gold(), "━", theme::gold())
        } else {
            (theme::muted(), "─", theme::faint())
        };
        top.push(Span::styled(label, text_style));
        bottom.push(Span::styled(rule.repeat(width), rule_style));
        top.push(Span::raw(" "));
        bottom.push(Span::styled("─", theme::faint()));

        app.hits.tabs.push((
            Rect::new(x, area.y, width as u16, area.height).intersection(area),
            *tab,
        ));
        x += width as u16 + 1;
    }
    let used: usize = bottom.iter().map(|s| s.content.chars().count()).sum();
    let fill = (area.width as usize).saturating_sub(used + 2);
    bottom.push(Span::styled("─".repeat(fill), theme::faint()));
    frame.render_widget(
        Paragraph::new(vec![Line::from(top), Line::from(bottom)]),
        area,
    );
}

/// The header's dashboard chip (top right): is it live, and for how long?
/// Clicking it is the same as pressing `w`.
fn draw_dashboard_chip(frame: &mut Frame, app: &mut App, area: Rect) {
    let local = crate::dashboard::local_url().is_some();
    let background = app
        .bg_dashboard
        .as_ref()
        .filter(|i| i.stops_at > crate::history::now_ms());
    let (dot, dot_style, label) = match (local, background) {
        (true, _) => ("●", theme::ok(), " dashboard live".to_string()),
        (false, Some(info)) => (
            "●",
            theme::ok(),
            format!(" dashboard live · {} left", info.remaining()),
        ),
        _ => ("○", theme::muted(), " dashboard".to_string()),
    };
    let spans = vec![
        Span::styled(dot, dot_style),
        Span::styled(label, theme::champagne()),
        Span::raw(" "),
        Span::styled(" w ", theme::key()),
        Span::raw("  "),
    ];
    let width: u16 = spans.iter().map(|s| s.content.chars().count() as u16).sum();
    if area.height == 0 || width + 20 > area.width {
        return;
    }
    let rect = Rect::new(area.right() - width, area.y, width, 1);
    frame.render_widget(Paragraph::new(Line::from(spans)), rect);
    app.hits.status.push((rect, key(KeyCode::Char('w'))));
}

/// Status-bar hints per tab: (key cap, action, key replayed on click).
fn hints(tab: Tab) -> Vec<(&'static str, &'static str, Option<KeyEvent>)> {
    let k = |c: char| Some(key(KeyCode::Char(c)));
    match tab {
        Tab::Flows => vec![
            ("enter", "run", Some(key(KeyCode::Enter))),
            ("p", "preview", k('p')),
            ("x", "export", k('x')),
            ("w", "dashboard", k('w')),
            ("e", "edit", k('e')),
            ("tab", "next", Some(key(KeyCode::Tab))),
            ("?", "help", k('?')),
            ("q", "quit", k('q')),
        ],
        Tab::Prompts | Tab::Skills => vec![
            ("↑↓", "select", None),
            ("pgdn", "scroll", Some(key(KeyCode::PageDown))),
            ("e", "edit", k('e')),
            ("w", "dashboard", k('w')),
            ("tab", "next", Some(key(KeyCode::Tab))),
            ("?", "help", k('?')),
            ("q", "quit", k('q')),
        ],
        Tab::Brands => vec![
            ("enter", "make default", Some(key(KeyCode::Enter))),
            ("r", "rescan", k('r')),
            ("s", "save", k('s')),
            ("w", "dashboard", k('w')),
            ("tab", "next", Some(key(KeyCode::Tab))),
            ("q", "quit", k('q')),
        ],
        Tab::Create => vec![
            ("⏎", "type / draft", None),
            ("tab", "next tab", Some(key(KeyCode::Tab))),
            ("esc", "stop typing", None),
            ("w", "dashboard", k('w')),
            ("?", "help", k('?')),
        ],
        Tab::Settings => vec![
            ("enter", "edit", Some(key(KeyCode::Enter))),
            ("space", "cycle", Some(key(KeyCode::Char(' ')))),
            ("d", "default", k('d')),
            ("s", "save", k('s')),
            ("R", "reset all", k('R')),
            ("w", "dashboard", k('w')),
            ("q", "quit", k('q')),
        ],
    }
}

fn draw_status(frame: &mut Frame, app: &mut App, area: Rect) {
    let right = if let Some((msg, kind, _)) = &app.toast {
        let style = match kind {
            ToastKind::Info => theme::info(),
            ToastKind::Success => theme::ok(),
            ToastKind::Error => theme::bad(),
        };
        Line::from(Span::styled(format!("{msg} "), style))
    } else if app.dirty() {
        Line::from(Span::styled("● unsaved — press s ", theme::warn()))
    } else {
        Line::from(Span::styled("✓ saved ", theme::faint()))
    };
    // Hints are clickable only where the right-hand message doesn't cover
    // them, and not at all while a text box has the keyboard (a click would
    // replay a key into the text).
    let covered_from = area.right().saturating_sub(right.width() as u16);
    let clickable = !(app.tab == Tab::Create && app.create.typing());

    let mut spans = vec![Span::raw(" ")];
    let mut x = area.x + 1;
    for (cap, what, replay) in hints(app.tab) {
        let cap = format!(" {cap} ");
        let what = format!(" {what}  ");
        let width = (cap.chars().count() + what.chars().count()) as u16;
        if let (Some(k), true) = (replay, clickable && x + width <= covered_from) {
            app.hits
                .status
                .push((Rect::new(x, area.y, width, 1).intersection(area), k));
        }
        x += width;
        spans.push(Span::styled(cap, theme::key()));
        spans.push(Span::styled(what, theme::muted()));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
    frame.render_widget(Paragraph::new(right).alignment(Alignment::Right), area);
}

/// A dialog drawn on top of another: only the top one is clickable.
fn hits_reset_for_overlay(hits: &mut super::mouse::Hits) {
    hits.buttons.clear();
    hits.browser_items.clear();
    hits.browser = None;
}

/// A centered rectangle of fixed size, clipped to `area`.
pub fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let [row] = Layout::vertical([Constraint::Length(height.min(area.height))])
        .flex(Flex::Center)
        .areas(area);
    let [cell] = Layout::horizontal([Constraint::Length(width.min(area.width))])
        .flex(Flex::Center)
        .areas(row);
    cell
}

/// Keep the tail of a long string, prefixed with an ellipsis.
pub fn shorten(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        s.to_string()
    } else {
        format!("…{}", s.chars().skip(count - max + 1).collect::<String>())
    }
}

/// Record helper used by panes: rows of a rendered list starting at the
/// list's scroll offset. `rows` holds (height, selection index) per item;
/// headers carry `None` and are not clickable.
pub fn record_rows(
    hits: &mut Vec<(Rect, usize)>,
    panel: Rect,
    offset: usize,
    rows: &[(u16, Option<usize>)],
) {
    let inner = panel.inner(Margin {
        horizontal: 1,
        vertical: 1,
    });
    let mut y = inner.y;
    for (height, idx) in rows.iter().skip(offset) {
        if y >= inner.bottom() {
            break;
        }
        let h = (*height).min(inner.bottom() - y);
        if let Some(i) = idx {
            hits.push((Rect::new(inner.x, y, inner.width, h), *i));
        }
        y += height;
    }
}
