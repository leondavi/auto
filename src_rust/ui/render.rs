//! Frame layout: header, tab bar, body and status bar. Per-tab body content
//! is drawn by [`super::panes`] (and [`super::runs`]), modal dialogs by
//! [`super::dialogs`]. While drawing, clickable regions are recorded in
//! `app.hits`.
//!
//! - **Header** (one row): the brand mark in the Aurora gradient, the
//!   version, the default agent and autonomy, and the dashboard chip.
//! - **Tabs**: number, name and count; the active one underlined in the
//!   gradient. Counts are left out where they don't fit.
//! - **Hint bar** and toasts: see [`super::status`].

use ratatui::layout::{Constraint, Flex, Layout, Margin, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use super::app::{App, Mode, Tab};
use super::wizard::RunWizard;
use super::{create, dialogs, note, panes, runs, status, theme};

/// Draw one full frame.
pub fn draw(frame: &mut Frame, app: &mut App) {
    app.hits.clear();
    let area = frame.area();
    frame.render_widget(Block::new().style(theme::base()), area);
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        too_small(frame, area);
        if theme::no_color() {
            theme::strip_colors(frame.buffer_mut());
        }
        return;
    }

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
    status::draw_toast(frame, app, body);
    status::draw(frame, app, status);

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
        | Mode::ConfirmDiscardDraft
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
        Mode::Help => dialogs::help(
            frame,
            &mut app.hits,
            &mut app.help_scroll,
            app.tab,
            app.timers.shown,
        ),
    }
    app.mode = mode;
    if theme::no_color() {
        theme::strip_colors(frame.buffer_mut());
    }
}

/// The smallest screen the UI draws on; below it, it asks for more room.
pub const MIN_WIDTH: u16 = 44;
pub const MIN_HEIGHT: u16 = 12;

/// A screen too small to be useful: say so, with the size, and how to
/// get out. The keys still work (the state is drawn again once it fits).
fn too_small(frame: &mut Frame, area: Rect) {
    let lines = vec![
        Line::from(theme::gradient("◆ auto", Modifier::BOLD)),
        Line::from(""),
        Line::styled("Make the window a little bigger", theme::accent_light()),
        Line::styled(
            format!(
                "{}×{} now, {MIN_WIDTH}×{MIN_HEIGHT} needed",
                area.width, area.height
            ),
            theme::muted(),
        ),
        Line::from(""),
        Line::styled("ctrl+c quits", theme::faint()),
    ];
    let height = (lines.len() as u16).min(area.height);
    let rect = centered(area, area.width, height);
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(ratatui::layout::Alignment::Center)
            .wrap(ratatui::widgets::Wrap { trim: true }),
        rect,
    );
}

/// The version as people say it: "0.5.4" (without a build note).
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

/// "● claude · may edit  ": the default agent (a green dot when installed,
/// a red ✗ when not, so it reads without colour too; hollow while the
/// scan runs) and the default autonomy.
fn agent_chip(app: &App) -> Vec<Span<'static>> {
    let brand = app.ws.config.default_brand.clone();
    let installed = app
        .scan
        .as_ref()
        .and_then(|s| s.iter().find(|d| d.id == brand))
        .map(|d| d.found());
    let (dot, dot_style) = match installed {
        Some(true) => ("●", theme::ok()),
        Some(false) => ("✗", theme::bad()),
        None => ("○", theme::muted()),
    };
    vec![
        Span::styled(dot, dot_style),
        Span::styled(format!(" {brand}"), theme::accent_light()),
        Span::styled(" · ", theme::faint()),
        Span::styled(autonomy_words(app.ws.config.autonomy), theme::silver()),
        Span::raw("   "),
    ]
}

/// The default autonomy as the header says it, in plain words.
fn autonomy_words(a: crate::config::Autonomy) -> &'static str {
    match a {
        crate::config::Autonomy::Plan => "read-only",
        crate::config::Autonomy::Edits => "may edit",
        crate::config::Autonomy::Full => "full access",
    }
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
/// accent with a gradient rule under it; counts only where all fit, and
/// tighter labels on a narrow screen (at the narrowest, only the active
/// tab is named).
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
    // Roomiest first: with counts, without, tight, then only the active
    // tab named (the others by number).
    let label = |i: usize, level: u8| -> (String, String, String) {
        let active = Tab::ALL[i] == app.tab;
        let n = i + 1;
        match level {
            0 | 1 => {
                let count = counts[i]
                    .filter(|_| level == 0)
                    .map(|c| format!(" {c}"))
                    .unwrap_or_default();
                (
                    format!(" {n} "),
                    Tab::ALL[i].title().to_string(),
                    format!("{count} "),
                )
            }
            2 => (
                format!("{n} "),
                Tab::ALL[i].title().to_string(),
                String::new(),
            ),
            _ if active => (
                format!("{n} "),
                Tab::ALL[i].title().to_string(),
                String::new(),
            ),
            _ => (format!(" {n} "), String::new(), String::new()),
        }
    };
    let width_of = |level: u8| -> usize {
        (0..Tab::ALL.len())
            .map(|i| {
                let (a, b, c) = label(i, level);
                a.chars().count() + b.chars().count() + c.chars().count() + 1
            })
            .sum::<usize>()
            + 1 // the margin, less the last tab's gap
    };
    let level = (0..3u8)
        .find(|l| width_of(*l) <= area.width as usize)
        .unwrap_or(3);

    let mut top = vec![Span::raw("  ")];
    let mut bottom = vec![Span::styled("──", theme::rule())];
    let mut x = area.x + 2;
    for (i, tab) in Tab::ALL.iter().enumerate() {
        let (num, name, count) = label(i, level);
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
