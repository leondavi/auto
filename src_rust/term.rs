//! Styled terminal output for the plain (non-UI) commands.
//!
//! A small palette matching the logo (champagne gold on graphite) rendered
//! with 24-bit ANSI colours. Colour is disabled automatically when stdout is
//! not a terminal or `NO_COLOR` is set.

use std::io::IsTerminal;
use std::sync::OnceLock;

use crate::compose::Plan;

/// RGB colours of the auto palette.
pub mod palette {
    pub const GOLD: (u8, u8, u8) = (222, 190, 128);
    pub const SILVER: (u8, u8, u8) = (206, 212, 222);
    pub const MUTED: (u8, u8, u8) = (128, 136, 150);
    pub const GREEN: (u8, u8, u8) = (126, 214, 160);
    pub const RED: (u8, u8, u8) = (240, 120, 120);
    pub const AMBER: (u8, u8, u8) = (240, 190, 100);
    pub const BLUE: (u8, u8, u8) = (130, 170, 240);
}

fn color_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal() && ansi_ok()
    })
}

/// Windows consoles need virtual-terminal processing switched on before
/// ANSI colours render; crossterm does that (and reports whether it could).
#[cfg(windows)]
fn ansi_ok() -> bool {
    ratatui::crossterm::ansi_support::supports_ansi()
}

#[cfg(not(windows))]
fn ansi_ok() -> bool {
    true
}

/// Wrap `text` in a foreground colour (and optionally bold).
pub fn paint(text: &str, (r, g, b): (u8, u8, u8), bold: bool) -> String {
    if !color_enabled() {
        return text.to_string();
    }
    let weight = if bold { "1;" } else { "" };
    format!("\x1b[{weight}38;2;{r};{g};{b}m{text}\x1b[0m")
}

pub fn gold(t: &str) -> String {
    paint(t, palette::GOLD, true)
}

pub fn silver(t: &str) -> String {
    paint(t, palette::SILVER, false)
}

pub fn muted(t: &str) -> String {
    paint(t, palette::MUTED, false)
}

pub fn green(t: &str) -> String {
    paint(t, palette::GREEN, true)
}

pub fn red(t: &str) -> String {
    paint(t, palette::RED, true)
}

pub fn blue(t: &str) -> String {
    paint(t, palette::BLUE, false)
}

/// The compact wordmark used at the top of listings.
pub fn banner() {
    println!(
        "{} {}  {}",
        gold("◆"),
        gold("a u t o"),
        muted("Set the route once. auto drives the distance.")
    );
}

/// A section heading with a count.
pub fn heading(title: &str, count: usize) {
    println!("\n{} {}", gold(title), muted(&format!("({count})")));
}

/// A two-column row: highlighted name padded to `width`, then a description.
pub fn row(name: &str, width: usize, desc: &str) {
    let pad = width.saturating_sub(name.chars().count());
    println!("  {}{}  {}", silver(name), " ".repeat(pad), muted(desc));
}

/// A `key  value` detail line.
pub fn kv(key: &str, value: &str) {
    println!("  {:<12} {}", muted(key), value);
}

pub fn dim(text: &str) {
    println!("{}", muted(text));
}

pub fn warn(text: &str) {
    eprintln!(
        "{} {}",
        paint("!", palette::AMBER, true),
        paint(text, palette::AMBER, false)
    );
}

pub fn error(text: &str) {
    eprintln!("{} {}", red("✗"), text);
}

pub fn success(text: &str) {
    println!("{} {}", green("✓"), text);
}

/// A titled, indented block of text (used by `--dry-run`).
pub fn section(title: &str, body: &str) {
    println!("\n  {}", blue(&format!("┌─ {title}")));
    for line in body.lines() {
        println!("  {} {}", blue("│"), line);
    }
    println!("  {}", blue("└─"));
}

/// Summary printed before a flow runs.
pub fn plan_header(plan: &Plan) {
    println!(
        "{} {} {} {}",
        gold("◆"),
        gold(&plan.flow),
        muted("via"),
        silver(&plan.brand)
    );
    for t in &plan.targets {
        println!("  {} {}", muted("→"), t.display());
    }
    for w in &plan.warnings {
        warn(w);
    }
}

/// Banner before each step.
pub fn step_banner(index: usize, total: usize, label: &str) {
    if total > 1 {
        println!(
            "\n{} {}",
            gold(&format!("[{index}/{total}]")),
            silver(label)
        );
    }
}

/// Text from an agent or a file, safe to print: every control character
/// (escape sequences that could retitle the terminal, write the clipboard
/// or move the cursor, and line breaks) becomes a space.
pub fn plain(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
