//! The Run dialog: what it will run on (Targets), the file browser, the
//! options as clickable chips, why it can't run yet (if so), and the
//! buttons — focusable with the keyboard, clickable with the mouse.

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

use super::{browser_list, frame_dialog};
use crate::catalog::Flow;
use crate::config::Autonomy;
use crate::ui::app::RunChoices;
use crate::ui::mouse::{ctrl, key, Hits};
use crate::ui::preflight::Refusal;
use crate::ui::run_dialog::{Focus, RunDialog};
use crate::ui::{theme, wrap};

/// What the Run dialog shows besides the flow and the file browser.
pub struct RunInfo<'a> {
    pub choices: &'a RunChoices,
    pub default_brand: &'a str,
    pub default_autonomy: Autonomy,
    /// Required variables that still have no value.
    pub missing: Vec<String>,
    /// Why the run can't start as it is (checked before every launch).
    pub refusal: Option<Refusal>,
}

/// The Run dialog: targets summary, file browser, options, status, buttons.
pub fn run(
    frame: &mut Frame,
    hits: &mut Hits,
    flow: &Flow,
    dialog: &mut RunDialog,
    info: &RunInfo,
) {
    let area = frame.area();
    let inner = frame_dialog(
        frame,
        hits,
        &format!("Run · {}", flow.name),
        area.width.saturating_sub(8).clamp(40, 110),
        area.height.saturating_sub(4).clamp(12, 34),
    );
    // Options take as many rows (up to three) as their chips need.
    let chips = run_chips(flow, info);
    let (_, rows) = place_chips(&chips, inner.width, MAX_CHIP_ROWS);
    let status_text = status_lines(dialog, info, inner.width);
    let [targets, list_area, options, status, row] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(3),
        Constraint::Length(rows),
        Constraint::Length(status_text.len() as u16),
        Constraint::Length(1),
    ])
    .areas(inner);

    frame.render_widget(
        Paragraph::new(targets_line(flow, dialog, info)).wrap(Wrap { trim: true }),
        targets,
    );
    let files_focused = !dialog.on_buttons();
    browser_list(frame, hits, list_area, &mut dialog.browser, files_focused);
    draw_chips(frame, hits, options, &chips);
    frame.render_widget(Paragraph::new(status_text), status);
    run_buttons(frame, hits, row, dialog.focus, info.refusal.is_none());
}

/// "Targets  2 a.md, docs/" — what the run gets as `--path`.
fn targets_line(flow: &Flow, dialog: &RunDialog, info: &RunInfo) -> Line<'static> {
    let browser = &dialog.browser;
    let mut spans = vec![Span::styled(" Targets  ", theme::muted())];
    if browser.marked.is_empty() {
        let needs = info.refusal.as_ref().is_some_and(|r| r.needs_target);
        let (text, style) = if needs {
            ("none yet: this flow needs one".to_string(), theme::warn())
        } else if flow.files.is_empty() {
            (
                "none (this flow doesn't need one)".to_string(),
                theme::faint(),
            )
        } else {
            (
                format!("none marked: the flow's own {}", flow.files.join(", ")),
                theme::faint(),
            )
        };
        spans.push(Span::styled(text, style));
    } else {
        let names: Vec<String> = browser.marked.iter().map(|p| browser.display(p)).collect();
        spans.push(Span::styled(format!("{} ", names.len()), theme::gold()));
        spans.push(Span::styled(names.join(", "), theme::champagne()));
    }
    Line::from(spans)
}

/// Rows the status above the buttons may take (a long reason wraps).
const MAX_STATUS_ROWS: usize = 3;

/// Above the buttons: a browser error, why the run can't start (wrapped,
/// so the key that fixes it always shows), or the keys for what has the
/// focus.
fn status_lines(dialog: &RunDialog, info: &RunInfo, width: u16) -> Vec<Line<'static>> {
    const PREFIX: &str = "Can't run yet: ";
    let (text, style) = if let Some(err) = &dialog.browser.error {
        (err.clone(), theme::bad())
    } else if let Some(r) = &info.refusal {
        let style = if dialog.tried {
            theme::bad()
        } else {
            theme::warn()
        };
        (format!("{PREFIX}{}", r.reason), style)
    } else {
        let hint = if dialog.on_buttons() {
            " ←→ choose · enter press · ↑ back to the files · esc cancel"
        } else {
            " space mark · enter open · . this folder · type to filter · tab ▶ Run"
        };
        return vec![Line::from(Span::styled(hint, theme::faint()))];
    };
    let bold = style.add_modifier(ratatui::style::Modifier::BOLD);
    wrap::lines(&text, width.saturating_sub(1))
        .into_iter()
        .take(MAX_STATUS_ROWS)
        .enumerate()
        .map(|(i, row)| match row.strip_prefix(PREFIX) {
            Some(rest) if i == 0 => Line::from(vec![
                Span::styled(format!(" {PREFIX}"), bold),
                Span::styled(rest.to_string(), style),
            ]),
            _ => Line::from(Span::styled(format!(" {row}"), style)),
        })
        .collect()
}

/// Run, Dry run, Cancel: the focused one in gold; Run (and Dry run, which
/// composes the same way) dimmed while the run can't start.
fn run_buttons(frame: &mut Frame, hits: &mut Hits, area: Rect, focus: Focus, ready: bool) {
    let wide = area.width >= 52;
    let list: [(&str, &str, KeyEvent, Focus); 3] = [
        ("▶ Run  ctrl+r", "▶ Run", ctrl('r'), Focus::Run),
        ("Dry run  ctrl+d", "Dry", ctrl('d'), Focus::DryRun),
        ("Cancel  esc", "Esc", key(KeyCode::Esc), Focus::Cancel),
    ];
    let mut x = area.right();
    for (long, short, k, f) in list.iter().rev() {
        let text = format!(" {} ", if wide { long } else { short });
        let w = text.chars().count() as u16;
        if x < area.x + w {
            break;
        }
        x -= w;
        let rect = Rect::new(x, area.y, w, 1);
        let blocked = !ready && *f != Focus::Cancel;
        let style: Style = match (*f == focus, blocked) {
            (true, false) => theme::key(),
            (true, true) => {
                theme::disabled_button().add_modifier(ratatui::style::Modifier::REVERSED)
            }
            (false, true) => theme::disabled_button(),
            (false, false) => theme::button(),
        };
        frame.render_widget(Paragraph::new(text).style(style), rect);
        hits.buttons.push((rect, *k));
        x = x.saturating_sub(1);
    }
}

/// Rows of option chips the Run dialog uses at most.
const MAX_CHIP_ROWS: u16 = 3;

/// One option of the Run dialog: a chip that replays its key on a click
/// (`None`: shown, not clickable).
struct Chip {
    label: String,
    key: Option<KeyEvent>,
    shortcut: &'static str,
    /// Drawn in amber: a missing variable, or full autonomy.
    attention: bool,
}

impl Chip {
    fn new(label: String, key: KeyEvent, shortcut: &'static str, attention: bool) -> Chip {
        Chip {
            label: format!(" {label} "),
            key: Some(key),
            shortcut,
            attention,
        }
    }

    fn hint(&self) -> String {
        if self.shortcut.is_empty() {
            String::new()
        } else {
            format!(" {} ", self.shortcut)
        }
    }

    /// Chip plus its shortcut hint.
    fn width(&self) -> u16 {
        (self.label.chars().count() + self.hint().chars().count()) as u16
    }
}

/// The Run dialog's options: variables, note, agent, one-run-per-file,
/// parallelism, autonomy, cost cap, tags, and any flows to run after it.
/// A value the flow sets is marked "(flow)"; one chosen here has no mark.
fn run_chips(flow: &Flow, info: &RunInfo) -> Vec<Chip> {
    let choices = info.choices;
    let agent = match (&choices.brand, &flow.brand) {
        (Some(b), _) => b.clone(),
        (None, Some(b)) => format!("{b} (flow)"),
        (None, None) => info.default_brand.to_string(),
    };
    let autonomy = match (choices.autonomy, flow.autonomy) {
        (Some(a), _) => a.label().to_string(),
        (None, Some(a)) => format!("{} (flow)", a.label()),
        (None, None) => info.default_autonomy.label().to_string(),
    };
    let full = choices
        .autonomy
        .or(flow.autonomy)
        .unwrap_or(info.default_autonomy)
        == Autonomy::Full;
    let cost = match (choices.max_cost, flow.max_cost) {
        (Some(c), _) => format!("${c:.2}"),
        (None, Some(c)) => format!("${c:.2} (flow)"),
        (None, None) => "none".to_string(),
    };
    let tags = if choices.tags.is_empty() {
        "none".to_string()
    } else {
        shorten_end(&choices.tags.join(","), 24)
    };
    let note = match &choices.note {
        Some(n) => shorten_end(&n.split_whitespace().collect::<Vec<_>>().join(" "), 32),
        None => "none".to_string(),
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
    let mut chips = Vec::new();
    // Variables: which required ones are still missing, or what's set.
    if !info.missing.is_empty() {
        let label = format!("needs: {}", shorten_end(&info.missing.join(", "), 40));
        chips.push(Chip::new(label, ctrl('v'), "ctrl+v", true));
    } else if !choices.vars.is_empty() {
        let set: Vec<String> = choices
            .vars
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        let label = format!("vars: {}", shorten_end(&set.join(" "), 40));
        chips.push(Chip::new(label, ctrl('v'), "ctrl+v", false));
    } else if !flow.vars.is_empty() || flow.is_chain() {
        chips.push(Chip::new("vars".into(), ctrl('v'), "ctrl+v", false));
    }
    chips.extend([
        Chip::new(format!("note: {note}"), ctrl('n'), "ctrl+n", false),
        Chip::new(format!("agent: {agent}"), ctrl('b'), "ctrl+b", false),
        Chip::new(each.to_string(), ctrl('e'), "ctrl+e", false),
        Chip::new(format!("parallel: {jobs}"), ctrl('j'), "ctrl+j", false),
        Chip::new(format!("autonomy: {autonomy}"), ctrl('a'), "ctrl+a", full),
        Chip::new(format!("max cost: {cost}"), ctrl('l'), "ctrl+l", false),
        Chip::new(format!("tag: {tags}"), ctrl('t'), "ctrl+t", false),
    ]);
    // Flows to run after this one (a chain made on the spot), when set.
    if !choices.then.is_empty() {
        chips.push(Chip {
            label: format!(
                " then: {} ",
                crate::chain::arrow(choices.then.iter().map(String::as_str))
            ),
            key: None,
            shortcut: "",
            attention: false,
        });
    }
    chips
}

/// Where each chip goes in rows `width` wide (`None`: it doesn't fit),
/// and how many rows that takes. Chips keep their order; one that doesn't
/// fit on the current row starts the next.
fn place_chips(chips: &[Chip], width: u16, max_rows: u16) -> (Vec<Option<(u16, u16)>>, u16) {
    let usable = width.saturating_sub(1);
    let (mut x, mut row) = (0u16, 0u16);
    let mut places = Vec::new();
    for chip in chips {
        let w = chip.width();
        if w > usable {
            places.push(None);
            continue;
        }
        if x + w > usable {
            if row + 1 >= max_rows {
                places.push(None);
                continue;
            }
            (x, row) = (0, row + 1);
        }
        places.push(Some((x, row)));
        x += w;
    }
    let rows = if places.iter().any(Option::is_some) {
        row + 1
    } else {
        1
    };
    (places, rows)
}

/// Draw the option chips into `area` and make them clickable.
fn draw_chips(frame: &mut Frame, hits: &mut Hits, area: Rect, chips: &[Chip]) {
    let (places, _) = place_chips(chips, area.width, area.height);
    for (chip, place) in chips.iter().zip(places) {
        let Some((dx, row)) = place else { continue };
        let (x, y) = (area.x + 1 + dx, area.y + row);
        let w = chip.label.chars().count() as u16;
        let rect = Rect::new(x, y, w, 1).intersection(area);
        let style = if chip.attention {
            theme::warn_button()
        } else {
            theme::button()
        };
        frame.render_widget(Paragraph::new(chip.label.as_str()).style(style), rect);
        if let Some(k) = chip.key {
            hits.buttons.push((rect, k));
        }
        let hint = chip.hint();
        let hint_rect = Rect::new(x + w, y, hint.chars().count() as u16, 1).intersection(area);
        frame.render_widget(Paragraph::new(hint).style(theme::faint()), hint_rect);
    }
}

/// Keep the head of a long string, ending with an ellipsis.
fn shorten_end(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let head: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{head}…")
    }
}
