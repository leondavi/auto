//! Visual theme of the UI: graphite surfaces with blue-violet accents,
//! matching the logo. All colours and reusable styles live here so the
//! layout code never hard-codes a colour.

use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, BorderType, Borders};

pub const BG: Color = Color::Rgb(11, 13, 22);
pub const PANEL: Color = Color::Rgb(18, 22, 38);
pub const BORDER: Color = Color::Rgb(46, 54, 86);
pub const BORDER_FOCUS: Color = Color::Rgb(129, 140, 248);
pub const ACCENT: Color = Color::Rgb(96, 165, 250);
pub const ACCENT_LIGHT: Color = Color::Rgb(191, 219, 254);
pub const VIOLET: Color = Color::Rgb(167, 139, 250);
pub const SILVER: Color = Color::Rgb(212, 218, 234);
pub const TEXT: Color = Color::Rgb(200, 205, 224);
pub const MUTED: Color = Color::Rgb(124, 132, 160);
pub const FAINT: Color = Color::Rgb(72, 80, 110);
pub const SELECT_BG: Color = Color::Rgb(32, 40, 74);
pub const GREEN: Color = Color::Rgb(126, 214, 160);
pub const RED: Color = Color::Rgb(240, 120, 120);
pub const AMBER: Color = Color::Rgb(240, 190, 100);
/// Informational text (code, notes): cyan, so it never reads as the accent.
pub const CYAN: Color = Color::Rgb(103, 212, 236);

pub fn base() -> Style {
    Style::new().fg(TEXT).bg(BG)
}

pub fn text() -> Style {
    Style::new().fg(TEXT)
}

pub fn muted() -> Style {
    Style::new().fg(MUTED)
}

pub fn faint() -> Style {
    Style::new().fg(FAINT)
}

pub fn silver() -> Style {
    Style::new().fg(SILVER)
}

pub fn accent() -> Style {
    Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
}

pub fn accent_light() -> Style {
    Style::new().fg(ACCENT_LIGHT)
}

pub fn ok() -> Style {
    Style::new().fg(GREEN)
}

pub fn bad() -> Style {
    Style::new().fg(RED)
}

pub fn warn() -> Style {
    Style::new().fg(AMBER)
}

pub fn info() -> Style {
    Style::new().fg(CYAN)
}

/// Highlight for the selected row of a list.
pub fn selected() -> Style {
    Style::new()
        .fg(ACCENT_LIGHT)
        .bg(SELECT_BG)
        .add_modifier(Modifier::BOLD)
}

/// Secondary buttons in dialogs.
pub fn button() -> Style {
    Style::new().fg(SILVER).bg(Color::Rgb(34, 41, 72))
}

/// A button that can't be used yet (e.g. Run while a target is missing).
pub fn disabled_button() -> Style {
    Style::new().fg(FAINT).bg(Color::Rgb(24, 29, 50))
}

/// Emphasised panel (the Directories section): accent double border.
pub fn feature_panel(title: &str) -> Block<'static> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Double)
        .border_style(Style::new().fg(ACCENT))
        .style(Style::new().bg(Color::Rgb(20, 24, 46)))
        .title(format!(" ◆ {title} "))
        .title_style(accent())
}

/// Key caps in the status bar, e.g. ` enter `.
pub fn key() -> Style {
    Style::new().fg(BG).bg(ACCENT).add_modifier(Modifier::BOLD)
}

/// A rounded panel; `focused` panels get an accent border.
pub fn panel(title: &str, focused: bool) -> Block<'static> {
    let border = if focused { BORDER_FOCUS } else { BORDER };
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border))
        .style(Style::new().bg(PANEL))
        .title(format!(" {title} "))
        .title_style(if focused { accent() } else { silver() })
}

/// A floating dialog box.
pub fn dialog(title: &str) -> Block<'static> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Double)
        .border_style(Style::new().fg(VIOLET))
        .style(Style::new().bg(PANEL))
        .title(format!(" {title} "))
        .title_style(accent())
}
