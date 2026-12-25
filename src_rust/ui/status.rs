//! The bottom of the screen: the key-hint bar and toasts.
//!
//! - **Hint bar** (the last row): only the keys that do something right
//!   now — for the tab, the selected thing and its state (an empty list
//!   offers a way to fill it; `pgdn` only when the details scroll; `s`
//!   only with unsaved settings, in amber). As many as fit, most useful
//!   first; `?` and `q` stay. While a dialog is open the dialog has its
//!   own keys, so the bar only says how to back out.
//! - **Toasts**: what just happened, in a small box at the bottom right
//!   of the body (green done, red failed, cyan for information), wrapped
//!   rather than cut. Over a dialog they take the hint bar's row instead,
//!   so they never cover its buttons.

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::Frame;

use super::app::{App, Mode, Tab, ToastKind};
use super::create::Phase;
use super::mouse::{ctrl, key};
use super::theme;
use crate::settings::Kind;
use crate::ui::wrap::{fit_head, width};

/// One hint: key cap, what it does, and the key a click replays (none:
/// shown but not clickable).
pub type Hint = (&'static str, &'static str, Option<KeyEvent>);

/// What the selected thing allows, for the hint bar.
#[derive(Debug, Clone, Copy, Default)]
struct Can {
    /// The tab's list has a selected row.
    item: bool,
    /// The details pane has more than fits (pgdn / pgup scroll it).
    scrolls: bool,
    /// Settings have unsaved changes.
    dirty: bool,
    /// Flows / Runs: the selected run (or flow's last run) can be continued.
    resume: bool,
    /// Flows: the selection is a chain (`c` edits it, `x` doesn't apply).
    chain: bool,
    /// Flows: the selection is a flow file that failed to load.
    broken: bool,
    /// Flows: the composed prompt is shown (`p` closes it).
    composed: bool,
    /// Runs: the selected run is in progress (it takes notes).
    note: bool,
    /// Runs: the selected run saved a failed check's output.
    log: bool,
    /// Runs: the list shows timers (`t`); `Some(active)` for the selected one.
    timers: Option<bool>,
    /// Brands: the scan is still looking.
    scanning: bool,
    /// Brands: the selected agent is already the default.
    default_brand: bool,
    /// Settings: the selected one has its default value.
    at_default: bool,
    /// Settings: what enter does to the selected one.
    setting: Option<&'static str>,
}

/// The hints for a tab, most useful first. `?` and `q` come last and are
/// kept when room is short.
fn hints(app: &App, can: Can) -> Vec<Hint> {
    let k = |c: char| Some(key(KeyCode::Char(c)));
    let enter = Some(key(KeyCode::Enter));
    let mut out: Vec<Hint> = Vec::new();
    let mut quit = true;
    match app.tab {
        Tab::Flows if !can.item => {
            out.push(("n", "new flow", k('n')));
            out.push(("i", "add starter flows", k('i')));
        }
        Tab::Flows if can.broken => out.push(("e", "fix it in your editor", k('e'))),
        Tab::Flows => {
            out.push(("enter", "run", enter));
            if can.resume {
                out.push(("R", "continue last run", k('R')));
            }
            out.push(("c", if can.chain { "edit chain" } else { "chain" }, k('c')));
            out.push(("p", if can.composed { "summary" } else { "prompt" }, k('p')));
            out.push(("e", "edit", k('e')));
            if !can.chain {
                out.push(("x", "export", k('x')));
            }
            out.push(("n", "new", k('n')));
            out.push(("w", "dashboard", k('w')));
        }
        Tab::Runs if can.timers.is_some() => {
            if can.timers == Some(true) {
                out.push(("p", "pause", k('p')));
                out.push(("x", "stop", k('x')));
            }
            if app.timers.list.iter().any(crate::timer::Timer::active) {
                out.push(("F", "flush", k('F')));
            }
            out.push(("t", "runs", k('t')));
            out.push(("r", "refresh", k('r')));
        }
        Tab::Runs => {
            if !can.item && !app.history.loading() {
                out.push(("1", "pick a flow to run", k('1')));
            }
            if can.resume {
                out.push(("enter", "continue", enter));
            }
            if can.note {
                out.push(("n", "note", k('n')));
            }
            if can.log {
                out.push(("e", "check output", k('e')));
            }
            if app.runs_here || !app.history.runs.is_empty() {
                let what = if app.runs_here {
                    "all folders"
                } else {
                    "this folder"
                };
                out.push(("h", what, k('h')));
            }
            out.push(("t", "timers", k('t')));
            out.push(("r", "refresh", k('r')));
            out.push(("w", "dashboard", k('w')));
        }
        Tab::Prompts | Tab::Skills if !can.item => {
            out.push(("3", "create a flow", k('3')));
        }
        Tab::Prompts | Tab::Skills => {
            out.push(("e", "edit", k('e')));
            out.push(("w", "dashboard", k('w')));
        }
        Tab::Brands => {
            if can.item && !can.default_brand {
                out.push(("enter", "make default", enter));
            }
            out.push(("t", "teach agents", k('t')));
            if !can.scanning {
                out.push(("r", "rescan", k('r')));
            }
            out.push(("e", "edit config", k('e')));
        }
        Tab::Create => {
            let typing = app.create.typing();
            quit = !typing;
            out.extend(create_hints(app));
            if !typing {
                out.push(("tab", "next tab", Some(key(KeyCode::Tab))));
            }
        }
        Tab::Settings => {
            if let Some(what) = can.setting {
                out.push(("enter", what, enter));
            }
            if !can.at_default {
                out.push(("d", "default", k('d')));
            }
            out.push(("e", "edit file", k('e')));
            out.push(("R", "reset all", k('R')));
        }
    }
    if can.scrolls {
        out.push(("pgdn", "scroll", Some(key(KeyCode::PageDown))));
    }
    if can.dirty {
        out.insert(0, ("s", "save settings", k('s')));
    }
    if !app.create.typing() || app.tab != Tab::Create {
        out.push(("?", "keys", k('?')));
    }
    if quit {
        out.push(("q", "quit", k('q')));
    }
    out
}

/// The Create tab's keys for where it is (the buttons on the tab say
/// the same; these are for the keyboard).
fn create_hints(app: &App) -> Vec<Hint> {
    let k = |c: char| Some(key(KeyCode::Char(c)));
    let enter = Some(key(KeyCode::Enter));
    let esc = Some(key(KeyCode::Esc));
    let c = &app.create;
    match &c.phase {
        Phase::Describe if c.editing => vec![
            ("enter", "draft it", enter),
            ("esc", "stop typing", esc),
            ("ctrl+b", "agent", Some(ctrl('b'))),
        ],
        Phase::Describe if c.input.value.trim().is_empty() => {
            vec![("enter", "start describing", enter), ("a", "agent", k('a'))]
        }
        Phase::Describe => vec![
            ("d", "draft it", k('d')),
            ("enter", "edit", enter),
            ("a", "agent", k('a')),
        ],
        Phase::Drafting { .. } => vec![("esc", "cancel", esc)],
        Phase::Review { problems, .. } => {
            let mut v = Vec::new();
            if problems.is_empty() {
                v.push(("a", "approve", k('a')));
            }
            v.push(("r", "revise", k('r')));
            v.push(("n", "discard", k('n')));
            v
        }
        Phase::Revise { .. } => vec![("enter", "redraft", enter), ("esc", "back", esc)],
        Phase::Saved { .. } => vec![("o", "open in Flows", k('o')), ("enter", "new flow", enter)],
    }
}

/// What the selected thing on the current tab allows.
fn can(app: &App) -> Can {
    let base = Can {
        item: app.has_selection(),
        scrolls: app.hits.detail_more,
        dirty: app.dirty(),
        ..Can::default()
    };
    match app.tab {
        Tab::Flows => Can {
            resume: app
                .catalog
                .flows
                .get(app.selected())
                .and_then(|f| app.history.latest(&f.name))
                .is_some_and(|r| r.resumable()),
            chain: app
                .catalog
                .flows
                .get(app.selected())
                .is_some_and(crate::catalog::Flow::is_chain),
            broken: app.selected_broken_flow().is_some(),
            composed: app.show_composed,
            ..base
        },
        Tab::Runs if app.timers.shown => Can {
            timers: Some(
                app.selected_timer()
                    .is_some_and(crate::timer::Timer::active),
            ),
            ..base
        },
        Tab::Runs => app.selected_run().map_or(base, |r| Can {
            resume: r.resumable(),
            note: r.status == crate::history::Status::Running,
            log: r.facts.check_log().is_some(),
            ..base
        }),
        Tab::Brands => Can {
            scanning: app.scanning() || app.scan.is_none(),
            default_brand: app
                .scan
                .as_ref()
                .and_then(|s| s.get(app.selected()))
                .is_some_and(|d| d.id == app.ws.config.default_brand),
            ..base
        },
        Tab::Settings => {
            let setting = app.current_setting();
            Can {
                at_default: setting.is_none_or(|s| {
                    crate::settings::get(&app.ws.config, &s.key).ok()
                        == crate::settings::get(&crate::config::Config::default(), &s.key).ok()
                }),
                setting: setting.map(|s| match s.kind {
                    Kind::Choice(_) => "change",
                    Kind::Text | Kind::Args => "edit",
                    Kind::Dirs(_) => "manage folders",
                }),
                ..base
            }
        }
        _ => base,
    }
}

/// A dialog's own keys in the hint bar's style: each key as a cap, then
/// what it does; as many as fit in `room` columns, in order.
pub fn key_hints(keys: &[(&str, &str)], room: u16) -> Line<'static> {
    let mut spans = vec![Span::raw(" ")];
    let mut used = 1;
    for (cap, what) in keys {
        let cap = format!(" {cap} ");
        let what = format!(" {what}  ");
        let w = width(&cap) + width(&what);
        // The last label's trailing spaces may run past the edge.
        if used + w - 2 > room as usize {
            break;
        }
        used += w;
        spans.push(Span::styled(cap, theme::keycap()));
        spans.push(Span::styled(what, theme::muted()));
    }
    Line::from(spans)
}

/// The mark and colour of a toast.
fn toast_look(kind: ToastKind) -> (&'static str, Style) {
    match kind {
        ToastKind::Info => ("•", theme::info()),
        ToastKind::Success => ("✓", theme::ok()),
        ToastKind::Error => ("✗", theme::bad()),
    }
}

/// The hint bar (the last row).
pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    if !matches!(app.mode, Mode::Normal) {
        draw_dialog_bar(frame, app, area);
        return;
    }
    // Hints are clickable only while no text box has the keyboard (a
    // click would replay a key into the text).
    let clickable = !(app.tab == Tab::Create && app.create.typing());
    let room = area.width.saturating_sub(1);

    let list = hints(app, can(app));
    let width_of = |(cap, what, _): &Hint| (cap.chars().count() + what.chars().count() + 5) as u16;
    // As many as fit, most useful first; `?` and `q` are kept whenever
    // anything is shown.
    let tail = list
        .iter()
        .position(|(cap, _, _)| *cap == "?" || *cap == "q")
        .unwrap_or(list.len());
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
    let spans = hint_spans(app, area, &list, &shown, clickable);
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// Key caps and labels for the hints at `shown`, recording click regions.
fn hint_spans(
    app: &mut App,
    area: Rect,
    list: &[Hint],
    shown: &[usize],
    clickable: bool,
) -> Vec<Span<'static>> {
    let mut spans = vec![Span::raw(" ")];
    let mut x = area.x + 1;
    for &i in shown {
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
        // Unsaved settings stand out: the one hint in amber.
        let style = if replay == Some(key(KeyCode::Char('s'))) {
            theme::warn()
        } else {
            theme::muted()
        };
        spans.push(Span::styled(cap, theme::keycap()));
        spans.push(Span::styled(what, style));
    }
    spans
}

/// Under a dialog: how to back out, and the latest toast in full.
fn draw_dialog_bar(frame: &mut Frame, app: &App, area: Rect) {
    let back = if matches!(app.mode, Mode::Help) {
        " close "
    } else {
        " back "
    };
    let mut spans = vec![
        Span::raw(" "),
        Span::styled(" esc ", theme::keycap()),
        Span::styled(back, theme::muted()),
    ];
    if let Some((msg, kind, _)) = &app.toast {
        let (mark, style) = toast_look(*kind);
        let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        let room = (area.width as usize).saturating_sub(used + 5);
        spans.push(Span::raw("  "));
        spans.push(Span::styled(format!("{mark} "), style));
        spans.push(Span::styled(fit_head(msg, room), style));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// The latest toast, in a box at the bottom right of `body` (only while
/// no dialog is open; see [`draw_dialog_bar`]).
pub fn draw_toast(frame: &mut Frame, app: &mut App, body: Rect) {
    let Some((msg, kind, _)) = &app.toast else {
        return;
    };
    if !matches!(app.mode, Mode::Normal) || body.width < 24 || body.height < 5 {
        return;
    }
    let (mark, style) = toast_look(*kind);
    let max_w = (body.width.saturating_sub(6)).min(64);
    let text_w = max_w.saturating_sub(6).max(10);
    let mut lines = super::wrap::lines(msg, text_w);
    if lines.len() > 4 {
        lines.truncate(4);
        if let Some(last) = lines.last_mut() {
            *last = fit_head(&format!("{last} …"), text_w as usize);
        }
    }
    let widest = lines.iter().map(|l| width(l)).max().unwrap_or(0) as u16;
    let width = (widest + 6).min(max_w);
    let height = lines.len() as u16 + 2;
    // Inside the bottom right of the details pane, its border left whole.
    let area = Rect::new(
        body.right().saturating_sub(width + 2),
        body.bottom().saturating_sub(height + 1),
        width,
        height,
    )
    .intersection(body);
    let block = Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(style)
        .style(Style::new().bg(theme::PANEL));
    let body_lines: Vec<Line> = lines
        .into_iter()
        .enumerate()
        .map(|(i, l)| {
            let lead = if i == 0 {
                format!("{mark} ")
            } else {
                "  ".into()
            };
            Line::from(vec![
                Span::styled(format!(" {lead}"), style),
                Span::styled(l, theme::text()),
            ])
        })
        .collect();
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(body_lines).block(block), area);
    app.hits.toast = Some(area);
}
