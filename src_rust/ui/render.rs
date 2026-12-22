//! Frame layout: header, tab bar, body and status bar. Per-tab body content
//! is drawn by [`super::panes`] (and [`super::runs`]), modal dialogs by
//! [`super::dialogs`]. While drawing, clickable regions are recorded in
//! `app.hits`.
//!
//! - **Header** (one row): the brand mark in the Aurora gradient, the
//!   version, the default agent and autonomy, and the dashboard chip.
//! - **Tabs**: number, name and count; the active one underlined in the
//!   gradient. Counts are left out where they don't fit.
//! - **Status bar**: the keys of the tab, as many as fit beside the
//!   message on the right (a toast, or whether settings are saved).

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Margin, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use super::app::{App, Mode, Tab, ToastKind};
use super::mouse::key;
use super::wizard::RunWizard;
use super::{create, dialogs, note, panes, runs, theme};

/// Draw one full frame.
pub fn draw(frame: &mut Frame, app: &mut App) {
    app.hits.clear();
    let area = frame.area();
    frame.render_widget(Block::new().style(theme::base()), area);

    // A taller screen gets a row of air above the header.
    let air = u16::from(area.height >= 32);
    let [_, header, tabs, body, status] = Layout::vertical([
        Constraint::Length(air),
        Constraint::Length(1),
        Constraint::Length(2),
        Constraint::Min(5),
        Constraint::Length(1),
    ])
    .areas(area);

    draw_header(frame, app, header);
    draw_tabs(frame, app, tabs);
    let body = body.inner(Margin {
        horizontal: 1,
        vertical: 0,
    });
    match app.tab {
        Tab::Flows => panes::flows(frame, app, body),
        Tab::Runs if app.timers.shown => runs::draw_timers(frame, app, body),
        Tab::Runs => runs::draw(frame, app, body),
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
        Mode::RunWizard(wizard) => run_wizard(frame, app, wizard),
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
        Mode::LiveNote(live) => runs::live_note(frame, &mut app.hits, live),
        Mode::ConfirmReset
        | Mode::ConfirmQuit
        | Mode::DashboardStart
        | Mode::DashboardRunning(_)
        | Mode::ConfirmExport(_)
        | Mode::ConfirmTeach
        | Mode::ConfirmHardNote(..)
        | Mode::ConfirmStopTimer(_)
        | Mode::ConfirmFlushTimers { .. }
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
        Mode::Help => dialogs::help(frame, &mut app.hits, &mut app.help_scroll),
    }
    app.mode = mode;
}

/// The version as people say it: "0.5.0" (without a build note).
fn version() -> &'static str {
    let v = env!("AUTO_VERSION");
    v.split_whitespace().next().unwrap_or(v)
}

/// One row: the brand mark and version (and the slogan where it fits) on
/// the left; the default agent and the dashboard chip on the right.
fn draw_header(frame: &mut Frame, app: &mut App, area: Rect) {
    if area.height == 0 {
        return;
    }
    let chip = dashboard_chip(app);
    let agent = agent_chip(app);
    let chip_w: u16 = chip.iter().map(|s| s.content.chars().count() as u16).sum();
    let agent_w: u16 = agent.iter().map(|s| s.content.chars().count() as u16).sum();

    let mut left = vec![Span::raw("  ")];
    left.extend(theme::gradient("◆ auto", Modifier::BOLD));
    left.push(Span::styled(format!("  {}", version()), theme::faint()));
    let used: u16 = left.iter().map(|s| s.content.chars().count() as u16).sum();
    const SLOGAN: &str = "   Set the route once. auto drives the distance.";
    let slogan_w = SLOGAN.chars().count() as u16;
    if used + slogan_w + agent_w + chip_w + 4 <= area.width {
        left.push(Span::styled(SLOGAN, theme::muted()));
    }
    frame.render_widget(Paragraph::new(Line::from(left)), area);

    // Right to left: the dashboard chip, then the agent (where they fit).
    let mut x = area.right();
    if chip_w + used + 2 <= area.width {
        x -= chip_w;
        let rect = Rect::new(x, area.y, chip_w, 1);
        frame.render_widget(Paragraph::new(Line::from(chip)), rect);
        app.hits.dashboard_chip = Some(rect);
    }
    if x > area.x + used + agent_w {
        x -= agent_w;
        frame.render_widget(
            Paragraph::new(Line::from(agent)),
            Rect::new(x, area.y, agent_w, 1),
        );
    }
}

/// "● claude · edits  ": the default agent (green when installed, red when
/// not, hollow while the scan runs) and the default autonomy.
fn agent_chip(app: &App) -> Vec<Span<'static>> {
    let brand = app.ws.config.default_brand.clone();
    let installed = app
        .scan
        .as_ref()
        .and_then(|s| s.iter().find(|d| d.id == brand))
        .map(|d| d.found());
    let (dot, dot_style) = match installed {
        Some(true) => ("●", theme::ok()),
        Some(false) => ("●", theme::bad()),
        None => ("○", theme::muted()),
    };
    vec![
        Span::styled(dot, dot_style),
        Span::styled(format!(" {brand}"), theme::accent_light()),
        Span::styled(" · ", theme::faint()),
        Span::styled(app.ws.config.autonomy.label(), theme::silver()),
        Span::raw("   "),
    ]
}

/// The dashboard chip: is it live, and for how long? Clicking it is the
/// same as pressing `w`.
fn dashboard_chip(app: &App) -> Vec<Span<'static>> {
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
            format!(" dashboard · {} left", info.remaining()),
        ),
        _ => ("○", theme::muted(), " dashboard".to_string()),
    };
    vec![
        Span::styled(dot, dot_style),
        Span::styled(label, theme::muted()),
        Span::raw(" "),
        Span::styled(" w ", theme::keycap()),
        Span::raw("  "),
    ]
}

/// The tab bar: " 1 Flows 3 " for each tab, the active one bold in the
/// accent with a gradient rule under it; counts only where all fit.
fn draw_tabs(frame: &mut Frame, app: &mut App, area: Rect) {
    let counts: Vec<Option<usize>> = Tab::ALL
        .iter()
        .map(|tab| match tab {
            Tab::Flows => Some(app.catalog.flows.len()),
            Tab::Runs => Some(app.history.runs.len()),
            Tab::Prompts => Some(app.catalog.prompts.len()),
            Tab::Skills => Some(app.catalog.skills.len()),
            _ => None,
        })
        .collect();
    let label = |i: usize, with_count: bool| -> (String, String, String) {
        let count = counts[i]
            .filter(|_| with_count)
            .map(|n| format!(" {n}"))
            .unwrap_or_default();
        (
            format!(" {} ", i + 1),
            Tab::ALL[i].title().to_string(),
            format!("{count} "),
        )
    };
    let width_of = |with_count: bool| -> usize {
        (0..Tab::ALL.len())
            .map(|i| {
                let (a, b, c) = label(i, with_count);
                a.chars().count() + b.chars().count() + c.chars().count() + 1
            })
            .sum::<usize>()
            + 2
    };
    let with_count = width_of(true) <= area.width as usize;

    let mut top = vec![Span::raw("  ")];
    let mut bottom = vec![Span::styled("──", theme::rule())];
    let mut x = area.x + 2;
    for (i, tab) in Tab::ALL.iter().enumerate() {
        let (num, name, count) = label(i, with_count);
        let width = num.chars().count() + name.chars().count() + count.chars().count();
        let active = *tab == app.tab;
        if active {
            top.push(Span::styled(num, theme::faint()));
            top.push(Span::styled(name, theme::accent()));
            top.push(Span::styled(count, theme::muted()));
            bottom.extend(theme::gradient(&"━".repeat(width), Modifier::empty()));
        } else {
            top.push(Span::styled(num, theme::faint()));
            top.push(Span::styled(name, theme::muted()));
            top.push(Span::styled(count, theme::faint()));
            bottom.push(Span::styled("─".repeat(width), theme::rule()));
        }
        top.push(Span::raw(" "));
        bottom.push(Span::styled("─", theme::rule()));
        app.hits.tabs.push((
            Rect::new(x, area.y, width as u16, area.height).intersection(area),
            *tab,
        ));
        x += width as u16 + 1;
    }
    let used: usize = bottom.iter().map(|s| s.content.chars().count()).sum();
    let fill = (area.width as usize).saturating_sub(used + 2);
    bottom.push(Span::styled("─".repeat(fill), theme::rule()));
    frame.render_widget(
        Paragraph::new(vec![Line::from(top), Line::from(bottom)]),
        area,
    );
}

/// What the selected thing allows, for the status bar's keys.
#[derive(Debug, Clone, Copy, Default)]
struct Can {
    /// Flows / Runs: the selected run (or flow's last run) can be continued.
    resume: bool,
    /// Runs: the selected run is in progress (it takes notes).
    note: bool,
    /// Runs: the selected run saved a failed check's output.
    log: bool,
    /// Runs: the list shows timers (`t`); `Some(active)` for the selected one.
    timers: Option<bool>,
}

/// Status-bar hints per tab, most useful first: (key cap, action, key
/// replayed on click). `?` and `q` come last and stay when room is short.
fn hints(tab: Tab, can: Can) -> Vec<(&'static str, &'static str, Option<KeyEvent>)> {
    let k = |c: char| Some(key(KeyCode::Char(c)));
    let enter = Some(key(KeyCode::Enter));
    let mut out = match tab {
        Tab::Flows => {
            let mut v = vec![("enter", "run", enter)];
            if can.resume {
                v.push(("R", "continue last run", k('R')));
            }
            v.extend([
                ("c", "chain", k('c')),
                ("p", "prompt", k('p')),
                ("x", "export", k('x')),
                ("e", "edit", k('e')),
                ("w", "dashboard", k('w')),
            ]);
            v
        }
        Tab::Runs if can.timers.is_some() => {
            let mut v = Vec::new();
            if can.timers == Some(true) {
                v.push(("p", "pause", k('p')));
                v.push(("x", "stop", k('x')));
            }
            v.extend([
                ("F", "flush", k('F')),
                ("t", "runs", k('t')),
                ("r", "refresh", k('r')),
            ]);
            v
        }
        Tab::Runs => {
            let mut v = Vec::new();
            if can.resume {
                v.push(("enter", "continue", enter));
            }
            if can.note {
                v.push(("n", "note", k('n')));
            }
            if can.log {
                v.push(("e", "check output", k('e')));
            }
            v.extend([
                ("t", "timers", k('t')),
                ("r", "refresh", k('r')),
                ("w", "dashboard", k('w')),
            ]);
            v
        }
        Tab::Prompts | Tab::Skills => vec![
            ("e", "edit", k('e')),
            ("pgdn", "scroll", Some(key(KeyCode::PageDown))),
            ("w", "dashboard", k('w')),
        ],
        Tab::Brands => vec![
            ("enter", "make default", enter),
            ("t", "teach", k('t')),
            ("r", "rescan", k('r')),
            ("s", "save", k('s')),
        ],
        Tab::Create => vec![
            ("⏎", "type / draft", None),
            ("tab", "next tab", Some(key(KeyCode::Tab))),
            ("esc", "stop typing", None),
        ],
        Tab::Settings => vec![
            ("enter", "edit", enter),
            ("space", "cycle", Some(key(KeyCode::Char(' ')))),
            ("d", "default", k('d')),
            ("s", "save", k('s')),
            ("R", "reset all", k('R')),
        ],
    };
    out.push(("?", "keys", k('?')));
    if tab != Tab::Create {
        out.push(("q", "quit", k('q')));
    }
    out
}

/// What the selected thing on the current tab allows.
fn can(app: &App) -> Can {
    match app.tab {
        Tab::Flows => Can {
            resume: app
                .catalog
                .flows
                .get(app.selected())
                .and_then(|f| app.history.latest(&f.name))
                .is_some_and(|r| r.resumable()),
            ..Can::default()
        },
        Tab::Runs if app.timers.shown => Can {
            timers: Some(
                app.selected_timer()
                    .is_some_and(crate::timer::Timer::active),
            ),
            ..Can::default()
        },
        Tab::Runs => app.selected_run().map_or_else(Can::default, |r| Can {
            resume: r.resumable(),
            note: r.status == crate::history::Status::Running,
            log: r.facts.check_log().is_some(),
            timers: None,
        }),
        _ => Can::default(),
    }
}

/// Keep the head of a status message within `max` chars.
fn fit_message(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{head}…")
}

fn draw_status(frame: &mut Frame, app: &mut App, area: Rect) {
    // The message on the right takes at most half the row.
    let room = (area.width as usize / 2).max(20);
    let right = if let Some((msg, kind, _)) = &app.toast {
        let (mark, style) = match kind {
            ToastKind::Info => ("ℹ ", theme::info()),
            ToastKind::Success => ("✓ ", theme::ok()),
            ToastKind::Error => ("✗ ", theme::bad()),
        };
        Line::from(vec![
            Span::styled(mark, style),
            Span::styled(
                format!("{} ", fit_message(msg, room.saturating_sub(3))),
                style,
            ),
        ])
    } else if app.dirty() {
        Line::from(Span::styled("● unsaved · s saves ", theme::warn()))
    } else {
        Line::from(Span::styled("✓ saved ", theme::faint()))
    };
    let right_w = right.width() as u16;
    // Hints are clickable only while no text box has the keyboard (a
    // click would replay a key into the text).
    let clickable = !(app.tab == Tab::Create && app.create.typing());
    let room = area.width.saturating_sub(right_w + 2);

    let list = hints(app.tab, can(app));
    let width_of = |(cap, what, _): &(&str, &str, Option<KeyEvent>)| {
        (cap.chars().count() + what.chars().count() + 5) as u16
    };
    // As many as fit, most useful first; the last two (keys, quit) are
    // kept whenever anything is shown.
    let tail = list.len().saturating_sub(2);
    let tail_w: u16 = list[tail..].iter().map(width_of).sum();
    let mut shown: Vec<usize> = Vec::new();
    let mut used = 1 + tail_w;
    for (i, h) in list.iter().enumerate().take(tail) {
        if used + width_of(h) > room {
            break;
        }
        used += width_of(h);
        shown.push(i);
    }
    if tail_w < room {
        shown.extend(tail..list.len());
    }

    let mut spans = vec![Span::raw(" ")];
    let mut x = area.x + 1;
    for i in shown {
        let (cap, what, replay) = list[i];
        let cap = format!(" {cap} ");
        let what = format!(" {what}  ");
        let width = (cap.chars().count() + what.chars().count()) as u16;
        if let (Some(k), true) = (replay, clickable) {
            app.hits
                .status
                .push((Rect::new(x, area.y, width, 1).intersection(area), k));
        }
        x += width;
        spans.push(Span::styled(cap, theme::keycap()));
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

/// The Run wizard for the selected flow.
fn run_wizard(frame: &mut Frame, app: &mut App, wizard: &mut RunWizard) {
    let Some(ctx) = app.wizard_ctx() else {
        return;
    };
    let targets = wizard.targets(&ctx, &app.run_choices);
    let check = app.run_check(&targets);
    let view = dialogs::WizardView {
        ctx: &ctx,
        choices: &app.run_choices,
        check,
    };
    dialogs::wizard(frame, &mut app.hits, &view, wizard);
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
