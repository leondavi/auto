//! Visual theme of the UI: graphite surfaces with champagne-gold accents,
//! matching the logo. All colours and reusable styles live here so the
//! layout code never hard-codes a colour.

use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, BorderType, Borders};

pub const BG: Color = Color::Rgb(17, 19, 24);
pub const PANEL: Color = Color::Rgb(24, 27, 34);
pub const BORDER: Color = Color::Rgb(52, 57, 70);
pub const BORDER_FOCUS: Color = Color::Rgb(150, 128, 86);
pub const GOLD: Color = Color::Rgb(222, 190, 128);
pub const CHAMPAGNE: Color = Color::Rgb(242, 226, 190);
pub const SILVER: Color = Color::Rgb(206, 212, 222);
pub const TEXT: Color = Color::Rgb(188, 194, 206);
pub const MUTED: Color = Color::Rgb(112, 120, 136);
pub const FAINT: Color = Color::Rgb(70, 76, 90);
pub const SELECT_BG: Color = Color::Rgb(46, 42, 34);
pub const GREEN: Color = Color::Rgb(126, 214, 160);
pub const RED: Color = Color::Rgb(240, 120, 120);
pub const AMBER: Color = Color::Rgb(240, 190, 100);
pub const BLUE: Color = Color::Rgb(130, 170, 240);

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

pub fn gold() -> Style {
    Style::new().fg(GOLD).add_modifier(Modifier::BOLD)
}

pub fn champagne() -> Style {
    Style::new().fg(CHAMPAGNE)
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
    Style::new().fg(BLUE)
}

/// Highlight for the selected row of a list.
pub fn selected() -> Style {
    Style::new()
        .fg(CHAMPAGNE)
        .bg(SELECT_BG)
        .add_modifier(Modifier::BOLD)
}

/// A chip that needs attention (e.g. missing variables).
pub fn warn_button() -> Style {
    Style::new().fg(BG).bg(AMBER).add_modifier(Modifier::BOLD)
}

/// Secondary buttons in dialogs.
pub fn button() -> Style {
    Style::new().fg(SILVER).bg(Color::Rgb(44, 48, 60))
}

/// A button that can't be used yet (e.g. Run while a target is missing).
pub fn disabled_button() -> Style {
    Style::new().fg(FAINT).bg(Color::Rgb(34, 37, 46))
}

/// Emphasised panel (the Directories section): gold double border.
pub fn feature_panel(title: &str) -> Block<'static> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Double)
        .border_style(Style::new().fg(GOLD))
        .style(Style::new().bg(Color::Rgb(30, 28, 24)))
        .title(format!(" ◆ {title} "))
        .title_style(gold())
}

/// Key caps in the status bar, e.g. ` enter `.
pub fn key() -> Style {
    Style::new().fg(BG).bg(GOLD).add_modifier(Modifier::BOLD)
}

/// A rounded panel; `focused` panels get a gold border.
pub fn panel(title: &str, focused: bool) -> Block<'static> {
    let border = if focused { BORDER_FOCUS } else { BORDER };
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border))
        .style(Style::new().bg(PANEL))
        .title(format!(" {title} "))
        .title_style(if focused { gold() } else { silver() })
}

/// A floating dialog box.
pub fn dialog(title: &str) -> Block<'static> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Double)
        .border_style(Style::new().fg(GOLD))
        .style(Style::new().bg(PANEL))
        .title(format!(" {title} "))
        .title_style(gold())
}
