//! The "Continue a run" dialog: what happened to the run, what a resume
//! keeps and runs again, and the ways to resume it (buttons that wrap onto
//! more rows on a narrow screen, the focused one explained underneath).
//! Text is left-aligned and wrapped at words, each paragraph whole.

use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use super::{buttons, buttons_width, frame_dialog, Button};
use crate::ui::app::{ago, ResumeOffer};
use crate::ui::browser::pretty_path;
use crate::ui::mouse::Hits;
use crate::ui::render::shorten;
use crate::ui::{theme, wrap};

/// Widest the dialog gets.
const MAX_WIDTH: u16 = 76;

pub fn resume(
    frame: &mut Frame,
    hits: &mut Hits,
    offer: &ResumeOffer,
    list: &[Button],
    about: &str,
) {
    let screen = frame.area().width.saturating_sub(4).max(20);
    let width = MAX_WIDTH.min(screen);
    // Inside the border, one column of margin on each side.
    let text_width = width.saturating_sub(4).max(1);
    let run = &offer.run;
    let mut when = format!(
        "run {} · {}",
        run.id,
        ago(run.started_at, crate::history::now_ms())
    );
    let here = std::env::current_dir().map(|d| d.display().to_string());
    if !run.cwd.is_empty() && here.as_deref().ok() != Some(run.cwd.as_str()) {
        let folder = pretty_path(std::path::Path::new(&run.cwd));
        when.push_str(&format!(" · in {}", shorten(&folder, 40)));
    }
    let paragraphs = [
        (run.headline(), theme::accent_light()),
        (offer.plan(), theme::text()),
        (when, theme::faint()),
    ];
    let body: Vec<(String, Style)> = paragraphs
        .iter()
        .flat_map(|(text, style)| {
            wrap::lines(text, text_width)
                .into_iter()
                .map(move |l| (l, *style))
        })
        .collect();
    let rows = button_rows(list, text_width);
    let about_lines = wrap::lines(about, text_width);
    let height = 2 + 1 + body.len() + 1 + rows.len() + about_lines.len() + 1;
    let inner = frame_dialog(frame, hits, "Continue a run", width, height as u16);
    let text_area = Rect::new(
        inner.x + 1,
        inner.y,
        inner.width.saturating_sub(2),
        inner.height,
    );

    let mut y = text_area.y + 1;
    for (line, style) in &body {
        y = text_row(frame, text_area, y, line, *style);
    }
    y += 1;
    for row in &rows {
        if y >= text_area.bottom() {
            break;
        }
        let w = buttons_width(row).min(text_area.width);
        buttons(frame, hits, Rect::new(text_area.x, y, w, 1), row);
        y += 1;
    }
    for line in &about_lines {
        y = text_row(frame, text_area, y, line, theme::muted());
    }
}

/// One line of text at row `y` of `area` (if it is inside); the next row.
fn text_row(frame: &mut Frame, area: Rect, y: u16, text: &str, style: Style) -> u16 {
    if y < area.bottom() {
        let rect = Rect::new(area.x, y, area.width, 1);
        frame.render_widget(
            Paragraph::new(Line::from(text.to_string())).style(style),
            rect,
        );
    }
    y.saturating_add(1)
}

/// The buttons, in as many rows as `width` needs (in order, greedily).
fn button_rows<'a>(list: &[Button<'a>], width: u16) -> Vec<Vec<Button<'a>>> {
    let mut rows: Vec<Vec<Button>> = Vec::new();
    for b in list {
        let fits = rows.last().is_some_and(|row| {
            let mut wider = row.clone();
            wider.push(*b);
            buttons_width(&wider) <= width
        });
        match rows.last_mut() {
            Some(row) if fits => row.push(*b),
            _ => rows.push(vec![*b]),
        }
    }
    rows
}
