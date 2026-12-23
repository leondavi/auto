//! Visual theme of the UI: the "Aurora" palette, blue `#60A5FA` to violet
//! `#A78BFA` on midnight `#0A0C14`, matching the logo. Notes and other
//! information are cyan, so they never read as the accent; ok, error and
//! warning keep their own colours. All colours and reusable styles live
//! here so the layout code never hard-codes a colour. With `NO_COLOR` set
//! the frame is drawn without colour ([`strip_colors`]).

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::{Block, BorderType, Borders};

/// Feature panels (the Directories section), a tint of the page.
pub const FEATURE_BG: Color = Color::Rgb(18, 22, 42);
/// A button that can't be used yet.
const DISABLED_BG: Color = Color::Rgb(24, 29, 50);
/// Midnight: the page.
pub const BG: Color = Color::Rgb(10, 12, 20);
/// Panels and dialogs, a step up from the page.
pub const PANEL: Color = Color::Rgb(16, 20, 34);
pub const BORDER: Color = Color::Rgb(40, 47, 76);
pub const BORDER_FOCUS: Color = Color::Rgb(129, 140, 248);
/// Aurora blue.
pub const ACCENT: Color = Color::Rgb(96, 165, 250);
pub const ACCENT_LIGHT: Color = Color::Rgb(191, 219, 254);
/// Aurora violet.
pub const VIOLET: Color = Color::Rgb(167, 139, 250);
pub const SILVER: Color = Color::Rgb(212, 218, 234);
pub const TEXT: Color = Color::Rgb(200, 205, 224);
pub const MUTED: Color = Color::Rgb(124, 132, 160);
pub const FAINT: Color = Color::Rgb(72, 80, 110);
pub const SELECT_BG: Color = Color::Rgb(30, 38, 70);
/// Key caps in the status bar and hints.
pub const CAP_BG: Color = Color::Rgb(28, 34, 60);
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

/// Group headings: the second brand colour, so they don't compete with
/// what is selected.
pub fn violet() -> Style {
    Style::new().fg(VIOLET).add_modifier(Modifier::BOLD)
}

/// Thin rules that separate groups.
pub fn rule() -> Style {
    Style::new().fg(BORDER)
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
    Style::new().fg(FAINT).bg(DISABLED_BG)
}

/// Emphasised panel (the Directories section): accent double border.
pub fn feature_panel(title: &str) -> Block<'static> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Double)
        .border_style(Style::new().fg(ACCENT))
        .style(Style::new().bg(FEATURE_BG))
        .title(format!(" ◆ {title} "))
        .title_style(accent())
}

/// The primary button, e.g. ` ▶ Run `: the accent filled in.
pub fn key() -> Style {
    Style::new().fg(BG).bg(ACCENT).add_modifier(Modifier::BOLD)
}

/// A key cap in the status bar or a hint, e.g. ` enter `: quieter than a
/// button, so a row of them reads as a legend.
pub fn keycap() -> Style {
    Style::new()
        .fg(ACCENT_LIGHT)
        .bg(CAP_BG)
        .add_modifier(Modifier::BOLD)
}

/// A rounded panel; `focused` panels get an accent border.
pub fn panel(title: &str, focused: bool) -> Block<'static> {
    let border = if focused { BORDER_FOCUS } else { BORDER };
    let title = if title.is_empty() {
        String::new()
    } else {
        format!(" {title} ")
    };
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border))
        .style(Style::new().bg(PANEL))
        .title(title)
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

/// `NO_COLOR` is set (and not empty): draw without colour.
pub fn no_color() -> bool {
    static NO_COLOR: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *NO_COLOR.get_or_init(|| std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()))
}

/// Take the colour out of a drawn frame (for `NO_COLOR`), keeping bold
/// and underline. What stood out by its background (the selected row,
/// key caps, buttons) is shown reversed instead, so it still stands out.
pub fn strip_colors(buf: &mut ratatui::buffer::Buffer) {
    for cell in &mut buf.content {
        let mark = match cell.bg {
            Color::Reset | BG | PANEL | FEATURE_BG => Modifier::empty(),
            DISABLED_BG => Modifier::DIM,
            _ => Modifier::REVERSED,
        };
        cell.fg = Color::Reset;
        cell.bg = Color::Reset;
        cell.modifier.insert(mark);
    }
}

/// The colour `t` of the way from `a` to `b` (0.0 to 1.0).
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) = (a, b) else {
        return a;
    };
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color::Rgb(ch(ar, br), ch(ag, bg), ch(ab, bb))
}

/// `text` painted blue to violet, one colour per character (the brand
/// gradient), with `modifier` (e.g. bold).
pub fn gradient(text: &str, modifier: Modifier) -> Vec<Span<'static>> {
    let n = text.chars().count().max(2) - 1;
    text.chars()
        .enumerate()
        .map(|(i, c)| {
            let fg = mix(ACCENT, VIOLET, i as f32 / n as f32);
            Span::styled(c.to_string(), Style::new().fg(fg).add_modifier(modifier))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gradient_runs_from_blue_to_violet() {
        let spans = gradient("auto", Modifier::BOLD);
        assert_eq!(spans.len(), 4);
        assert_eq!(spans[0].style.fg, Some(ACCENT));
        assert_eq!(spans[3].style.fg, Some(VIOLET));
        assert_eq!(mix(ACCENT, VIOLET, 0.5), Color::Rgb(132, 152, 250));
    }

    #[test]
    fn no_color_keeps_what_stands_out_reversed() {
        use ratatui::buffer::Buffer;
        use ratatui::layout::Rect;
        let mut buf = Buffer::empty(Rect::new(0, 0, 3, 1));
        buf[(0, 0)].set_style(base());
        buf[(1, 0)].set_style(selected());
        buf[(2, 0)].set_style(keycap());
        strip_colors(&mut buf);
        for x in 0..3 {
            assert_eq!(buf[(x, 0)].fg, Color::Reset);
            assert_eq!(buf[(x, 0)].bg, Color::Reset);
        }
        assert!(!buf[(0, 0)].modifier.contains(Modifier::REVERSED));
        assert!(buf[(1, 0)]
            .modifier
            .contains(Modifier::REVERSED | Modifier::BOLD));
        assert!(buf[(2, 0)].modifier.contains(Modifier::REVERSED));
    }
}
