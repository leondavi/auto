//! Frame layout: header, tab bar, body and status bar. Per-tab body content
//! is drawn by [`super::panes`], modal dialogs by [`super::dialogs`].
//! While drawing, clickable regions are recorded in `app.hits`.

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Margin, Rect};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use super::app::{missing_vars, run_vars, App, Mode, RunField, Tab, ToastKind};
use super::mouse::key;
use super::run_dialog::RunDialog;
use super::{create, dialogs, note, panes, theme};
use crate::catalog::Flow;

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
        Mode::LaunchFlow(dialog) => {
            run_dialog(frame, app, dialog);
        }
        Mode::RunInput(dialog, field, input) => {
            if let Some(flow) = run_dialog(frame, app, dialog) {
                let (title, help) = run_field_text(app, &flow, *field);
                hits_reset_for_overlay(&mut app.hits);
                dialogs::input(frame, &mut app.hits, &title, &help, input);
            }
        }
        Mode::RunNote(dialog, editor) => {
            if let Some(flow) = run_dialog(frame, app, dialog) {
                hits_reset_for_overlay(&mut app.hits);
                let scope = if flow.is_chain() {
                    "every link of this chain"
                } else {
                    "this run"
                };
                let help = format!(
                    "An instruction for the agent, added to every prompt of {scope} (e.g. \"keep the public API as it is\"). Empty: no note."
                );
                note::draw(
                    frame,
                    &mut app.hits,
                    &format!("Note · {}", flow.name),
                    &help,
                    editor,
                    ("Done", "Back"),
                );
            }
        }
        Mode::EditDirs(editor) => dialogs::dirs(frame, &mut app.hits, &app.ws, editor),
        Mode::SaveFolder(picker) => dialogs::save_folder(frame, &mut app.hits, picker),
        Mode::ChainBuilder(b) => dialogs::chain(
            frame,
            &mut app.hits,
            &app.catalog,
            &app.ws.config.default_brand,
            b,
        ),
        Mode::ResumeRun(_) => {
            app.mode = std::mem::replace(&mut mode, Mode::Normal);
            resume_dialog(frame, app);
            mode = std::mem::replace(&mut app.mode, Mode::Normal);
        }
        Mode::ResumeNote(offer, editor) => {
            // The dialog stays visible under the note box; only the box
            // takes clicks.
            app.mode = Mode::ResumeRun(offer.clone());
            resume_dialog(frame, app);
            app.mode = Mode::Normal;
            hits_reset_for_overlay(&mut app.hits);
            let scope = match offer.run.unit_word(1) {
                Some(word) => format!("of every {word} that runs again"),
                None => "when the run starts again".to_string(),
            };
            let help = format!(
                "An instruction for the agent, added to its prompt {scope} (e.g. \"the tests live in tests/, not test/\")."
            );
            note::draw(
                frame,
                &mut app.hits,
                &format!("Note · {}", offer.run.flow),
                &help,
                editor,
                ("Resume", "Back"),
            );
        }
        Mode::ConfirmReset
        | Mode::ConfirmQuit
        | Mode::DashboardStart
        | Mode::DashboardRunning(_)
        | Mode::ConfirmExport(_)
        | Mode::AddFolders(..)
        | Mode::ConfirmCreateHome => {
            // `mode` is taken out of `app` while drawing: put it back to ask.
            app.mode = std::mem::replace(&mut mode, Mode::Normal);
            let focus = app.confirm_focus();
            if let Some(dialog) = app.confirm() {
                let buttons: Vec<dialogs::Button> = dialog
                    .buttons
                    .iter()
                    .enumerate()
                    .map(|(i, (label, k))| (*label, *k, i == focus))
                    .collect();
                dialogs::confirm(
                    frame,
                    &mut app.hits,
                    dialog.title,
                    &dialog.question,
                    &buttons,
                );
            }
            mode = std::mem::replace(&mut app.mode, Mode::Normal);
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
    const SLOGAN: &str = "   Set the route once. auto drives the distance.";
    let mut title = vec![
        Span::styled("  ◆ ", theme::gold()),
        Span::styled("a u t o", theme::gold()),
        Span::styled(concat!(" v", env!("AUTO_VERSION")), theme::faint()),
    ];
    // The slogan only where it fits whole beside the status chip.
    let used: usize = title.iter().map(|s| s.content.chars().count()).sum();
    if used + SLOGAN.chars().count() <= left.width as usize {
        title.push(Span::styled(SLOGAN, theme::muted()));
    }
    let logo = Text::from(vec![Line::from(""), Line::from(title)]);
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
    app.hits.dashboard_chip = Some(rect);
}

/// Status-bar hints per tab: (key cap, action, key replayed on click).
/// `resumable`: the selected flow's last run can be continued (`R`).
fn hints(tab: Tab, resumable: bool) -> Vec<(&'static str, &'static str, Option<KeyEvent>)> {
    let k = |c: char| Some(key(KeyCode::Char(c)));
    match tab {
        Tab::Flows if resumable => vec![
            ("enter", "run", Some(key(KeyCode::Enter))),
            ("R", "continue last run", k('R')),
            ("c", "chain", k('c')),
            ("p", "preview", k('p')),
            ("x", "export", k('x')),
            ("e", "edit", k('e')),
            ("?", "help", k('?')),
            ("q", "quit", k('q')),
        ],
        Tab::Flows => vec![
            ("enter", "run", Some(key(KeyCode::Enter))),
            ("c", "chain", k('c')),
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
    let resumable = app.tab == Tab::Flows
        && app
            .catalog
            .flows
            .get(app.selected())
            .and_then(|f| app.history.latest(&f.name))
            .is_some_and(|r| r.resumable());
    for (cap, what, replay) in hints(app.tab, resumable) {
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

/// The "Continue a run" dialog (the mode must be `ResumeRun`), with its
/// buttons and the focused one's explanation.
fn resume_dialog(frame: &mut Frame, app: &mut App) {
    let focus = app.confirm_focus();
    let (Some(dialog), Mode::ResumeRun(offer)) = (app.confirm(), &app.mode) else {
        return;
    };
    let buttons: Vec<dialogs::Button> = dialog
        .buttons
        .iter()
        .enumerate()
        .map(|(i, (label, k))| (*label, *k, i == focus))
        .collect();
    let about = dialog
        .buttons
        .get(focus)
        .map(|(_, k)| offer.about(*k))
        .unwrap_or_default();
    let offer = offer.clone();
    dialogs::resume(frame, &mut app.hits, &offer, &buttons, &about);
}

/// The Run dialog for the selected flow; returns that flow.
fn run_dialog(frame: &mut Frame, app: &mut App, dialog: &mut RunDialog) -> Option<Flow> {
    let flow = app.catalog.flows.get(app.selected())?.clone();
    let refusal = app.run_refusal(&dialog.browser.marked);
    let info = dialogs::RunInfo {
        choices: &app.run_choices,
        default_brand: &app.ws.config.default_brand,
        default_autonomy: app.ws.config.autonomy,
        missing: missing_vars(&app.catalog, &flow, &app.run_choices),
        refusal,
    };
    dialogs::run(frame, &mut app.hits, &flow, dialog, &info);
    // A chain run without saving: say what runs after this flow.
    if let Some((then, needs)) = app.chain_banner() {
        dialogs::then_banner(frame, &app.hits, &then, &needs);
    }
    Some(flow)
}

/// Title and help of a Run dialog text field.
fn run_field_text(app: &App, flow: &Flow, field: RunField) -> (String, String) {
    match field {
        RunField::Vars => {
            let declared: Vec<String> = run_vars(&app.catalog, flow)
                .iter()
                .map(|(v, required)| {
                    let need = if *required { " (required)" } else { "" };
                    let desc = if v.description.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", v.description)
                    };
                    format!("{}{need}{desc}", v.name)
                })
                .collect();
            let help = match run_vars(&app.catalog, flow).first() {
                Some((first, _)) => format!("{} — e.g. {}=…", declared.join(" · "), first.name),
                None => "key=value pairs, space-separated; quote values with spaces".to_string(),
            };
            (format!("Variables · {}", flow.name), help)
        }
        RunField::MaxCost => {
            let otherwise = match flow.max_cost {
                Some(c) => format!("the flow's own cap (${c:.2})"),
                None => "no cap".to_string(),
            };
            let scope = if flow.is_chain() { "chain" } else { "run" };
            (
                format!("Max cost · {}", flow.name),
                format!(
                    "Stop before the next agent step once this {scope} has spent this many US dollars, as the agent reports it (auto offers to raise the cap). Empty: {otherwise}."
                ),
            )
        }
        RunField::Tags => (
            format!("Tag · {}", flow.name),
            "Labels for this run, comma-separated (letters, digits, - _ . / : @ +). The dashboard can filter by them.".to_string(),
        ),
    }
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
