//! Body content of each tab: a selectable list on the left and a detail /
//! preview panel on the right. Every list records its rows in `app.hits`
//! so they can be clicked.
//!
//! - `panes/flows.rs`    — the Flows tab (and the composed prompt)
//! - `panes/docs.rs`     — the Prompts and Skills tabs
//! - `panes/brands.rs`   — the Brands tab
//! - `panes/settings.rs` — the Settings tab

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{List, ListItem, Paragraph};
use ratatui::Frame;

use super::app::App;
use super::render::record_rows;
use super::theme;
use super::wrap::fit_head;

mod brands;
mod docs;
mod flows;
mod settings;
pub use brands::brands;
pub use docs::{prompts, skills};
#[cfg(test)]
pub use flows::COMPOSED;
pub use flows::{flows, run_command, ComposedCache};
pub use settings::settings;

/// Height of a two-line list item plus its spacer line.
const ITEM_HEIGHT: u16 = 3;

/// Below this width the list sits above the details instead of beside.
const STACK_BELOW: u16 = 70;
/// Up to this width a narrow list gets at least `NARROW_PCT` of the row,
/// so names and descriptions aren't cut to a few letters.
const NARROW_UP_TO: u16 = 100;
const NARROW_PCT: u16 = 42;

/// Split the body into the list and the details: side by side (the list
/// `left_pct` wide, wider on a narrow screen), or stacked, the list on
/// top, when the screen is too narrow for two columns.
pub(super) fn split(area: Rect, left_pct: u16) -> [Rect; 2] {
    if area.width < STACK_BELOW {
        let list = (area.height * 2 / 5).max(6).min(area.height);
        return Layout::vertical([Constraint::Length(list), Constraint::Min(0)]).areas(area);
    }
    let pct = if area.width <= NARROW_UP_TO {
        left_pct.max(NARROW_PCT)
    } else {
        left_pct
    };
    Layout::horizontal([Constraint::Percentage(pct), Constraint::Min(20)])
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
        Line::from(Span::styled(fit_head(desc, max), theme::muted())),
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
    position(frame, area, app.selected(), count);
    let rows: Vec<(u16, Option<usize>)> = (0..count).map(|i| (ITEM_HEIGHT, Some(i))).collect();
    let offset = app.list_state().offset();
    record_rows(&mut app.hits.items, area, offset, &rows);
}

/// " 2 of 5 " on a list's bottom border, where it fits (one row needs no
/// count).
pub(super) fn position(frame: &mut Frame, area: Rect, selected: usize, count: usize) {
    if count < 2 {
        return;
    }
    let text = format!(" {} of {count} ", selected.min(count - 1) + 1);
    let w = text.chars().count() as u16;
    if area.width > w + 4 && area.height > 2 {
        let at = Rect::new(area.x + 2, area.bottom() - 1, w, 1);
        frame.render_widget(Paragraph::new(text).style(theme::faint()), at);
    }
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
    app.hits.detail_more |= max > 0;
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

/// A key and what it does: ` n   describe a flow…` (the key as a cap).
pub(super) fn key_line(lines: &mut Vec<Line<'static>>, cap: &str, what: &str) {
    lines.push(Line::from(vec![
        Span::raw("   "),
        Span::styled(format!(" {cap} "), theme::keycap()),
        Span::styled(format!("  {what}"), theme::text()),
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
