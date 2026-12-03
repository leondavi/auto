//! The "Continue a run" dialog: what happened to the run, what a resume
//! keeps and runs again, and the ways to resume it (buttons that wrap onto
//! more rows on a narrow screen, the focused one explained underneath).

use ratatui::layout::{Alignment, Constraint, Layout, Margin, Rect};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

use super::{buttons, buttons_width, frame_dialog, Button};
use crate::ui::app::{ago, ResumeOffer};
use crate::ui::browser::pretty_path;
use crate::ui::mouse::Hits;
use crate::ui::render::shorten;
use crate::ui::theme;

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
    let text_width = width.saturating_sub(4).max(1);
    let run = &offer.run;
    let headline = run.headline();
    let plan = offer.plan();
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
    let rows = button_rows(list, text_width);
    let texts = [
        (headline.as_str(), wrapped(&headline, text_width)),
        (plan.as_str(), wrapped(&plan, text_width)),
        (when.as_str(), wrapped(&when, text_width)),
    ];
    let about_lines = wrapped(about, text_width);
    let body: u16 = texts.iter().map(|(_, n)| n).sum();
    let height = 2 + 1 + body + 1 + rows.len() as u16 + about_lines + 1;
    let inner = frame_dialog(frame, hits, "Continue a run", width, height);

    let mut constraints = vec![Constraint::Length(1)];
    constraints.extend(texts.iter().map(|(_, n)| Constraint::Length(*n)));
    constraints.push(Constraint::Length(1));
    constraints.extend(rows.iter().map(|_| Constraint::Length(1)));
    constraints.push(Constraint::Length(about_lines));
    let areas = Layout::vertical(constraints).split(inner);

    let styles = [theme::champagne(), theme::text(), theme::faint()];
    for (i, ((text, _), style)) in texts.iter().zip(styles).enumerate() {
        centered_text(frame, areas[1 + i], text, style);
    }
    let first_row = 1 + texts.len() + 1;
    for (i, row) in rows.iter().enumerate() {
        let area = areas[first_row + i];
        let w = buttons_width(row).min(area.width);
        let slot = Rect::new(area.x + (area.width - w) / 2, area.y, w, 1);
        buttons(frame, hits, slot, row);
    }
    centered_text(frame, areas[first_row + rows.len()], about, theme::muted());
}

fn centered_text(frame: &mut Frame, area: Rect, text: &str, style: ratatui::style::Style) {
    let area = area.inner(Margin {
        horizontal: 1,
        vertical: 0,
    });
    frame.render_widget(
        Paragraph::new(Line::from(text.to_string()))
            .style(style)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        area,
    );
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

/// Lines `text` takes when word-wrapped at `width` (at least one).
fn wrapped(text: &str, width: u16) -> u16 {
    let width = width.max(1) as usize;
    let mut lines = 1;
    let mut used = 0;
    for word in text.split_whitespace() {
        let len = word.chars().count();
        let need = if used == 0 { len } else { used + 1 + len };
        if used > 0 && need > width {
            lines += 1;
            used = len;
        } else {
            used = need;
        }
        // A word longer than the line is broken across lines.
        while used > width {
            lines += 1;
            used -= width;
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::wrapped;

    #[test]
    fn counts_wrapped_lines() {
        assert_eq!(wrapped("", 10), 1);
        assert_eq!(wrapped("one two", 10), 1);
        assert_eq!(wrapped("one two three", 10), 2);
        assert_eq!(wrapped(&"x".repeat(25), 10), 3);
    }
}
