//! Styled terminal output for the plain (non-UI) commands.
//!
//! A small palette matching the logo (blue and violet on midnight) rendered
//! with 24-bit ANSI colours. Colour is disabled automatically when stdout
//! or stderr is not a terminal (auto paints text for both, so a redirected
//! stream never gets escape codes), or `NO_COLOR` is set to anything but
//! an empty string (<https://no-color.org>).

use std::io::IsTerminal;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use crate::compose::Plan;

/// RGB colours of the auto palette.
pub mod palette {
    pub const ACCENT: (u8, u8, u8) = (96, 165, 250);
    pub const VIOLET: (u8, u8, u8) = (167, 139, 250);
    pub const SILVER: (u8, u8, u8) = (212, 218, 234);
    pub const MUTED: (u8, u8, u8) = (132, 140, 168);
    pub const GREEN: (u8, u8, u8) = (126, 214, 160);
    pub const RED: (u8, u8, u8) = (240, 120, 120);
    pub const AMBER: (u8, u8, u8) = (240, 190, 100);
    pub const CYAN: (u8, u8, u8) = (103, 212, 236);
}

fn color_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        wants_color(
            std::env::var_os("NO_COLOR").as_deref(),
            std::io::stdout().is_terminal(),
            std::io::stderr().is_terminal(),
        ) && ansi_ok()
    })
}

/// Colour, given `NO_COLOR` and which streams are terminals. Colour
/// helpers return strings that end up on either stream (`eprintln!` of a
/// painted word is common), so both must be terminals: `auto … 2> log`
/// must not fill the log with escape codes. An empty `NO_COLOR` counts as
/// unset, as the convention says (the UI reads it the same way).
fn wants_color(no_color: Option<&std::ffi::OsStr>, stdout_tty: bool, stderr_tty: bool) -> bool {
    no_color.is_none_or(|v| v.is_empty()) && stdout_tty && stderr_tty
}

/// Columns `s` takes in a terminal (a CJK character or an emoji takes two).
fn columns(s: &str) -> usize {
    unicode_width::UnicodeWidthStr::width(s)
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

pub fn accent(t: &str) -> String {
    paint(t, palette::ACCENT, true)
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

pub fn cyan(t: &str) -> String {
    paint(t, palette::CYAN, false)
}

/// `text` painted letter by letter from the accent blue to violet, like
/// the logo (plain text when colour is off).
pub fn gradient(text: &str) -> String {
    if !color_enabled() {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let last = chars.len().saturating_sub(1).max(1) as f32;
    let (a, b) = (palette::ACCENT, palette::VIOLET);
    let mix = |x: u8, y: u8, t: f32| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    let mut out = String::new();
    for (i, c) in chars.iter().enumerate() {
        let t = i as f32 / last;
        let (r, g, bl) = (mix(a.0, b.0, t), mix(a.1, b.1, t), mix(a.2, b.2, t));
        out.push_str(&format!("\x1b[1;38;2;{r};{g};{bl}m{c}"));
    }
    out.push_str("\x1b[0m");
    out
}

/// The compact wordmark used at the top of listings.
pub fn banner() {
    println!(
        "{} {}  {}",
        paint("◆", palette::VIOLET, true),
        gradient("a u t o"),
        muted("Set the route once. auto drives the distance.")
    );
}

/// A section heading with a count.
pub fn heading(title: &str, count: usize) {
    println!("\n{} {}", accent(title), muted(&format!("({count})")));
}

/// A two-column row: highlighted name padded to `width`, then a description.
pub fn row(name: &str, width: usize, desc: &str) {
    let pad = width.saturating_sub(columns(name));
    println!("  {}{}  {}", silver(name), " ".repeat(pad), muted(desc));
}

/// Someone can be asked: both stdin and stderr are terminals. (It shows
/// a terminal answers, not that a person does: a program can fake one.)
pub fn interactive() -> bool {
    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

/// Ask a yes/no question on stderr (stdout may carry JSON); no is the
/// default. Call only when [`interactive`].
pub fn ask(question: &str) -> bool {
    use std::io::Write;
    eprint!("{} {question} [y/N] ", accent("?"));
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

/// Ask a yes/no question when someone can answer ([`interactive`]); with
/// no terminal, fail and say which flag answers it instead. The question
/// goes to stderr, so stdout (JSON, a pipe) never carries it.
pub fn confirm(question: &str, flag: &str) -> anyhow::Result<bool> {
    if !interactive() {
        return Err(hinted(
            "refusing to continue without confirmation (no terminal to ask in)",
            &format!("pass {flag} to confirm without asking"),
        ));
    }
    Ok(ask(question))
}

/// Set once a command printed its JSON result on stdout, so an error that
/// follows (a failed run, a refused packet) isn't printed as a second
/// JSON document.
static JSON_PRINTED: AtomicBool = AtomicBool::new(false);

/// Print a command's JSON result on stdout, one document: indented for a
/// person at a terminal, compact for a program or an agent reading a pipe
/// (the same keys either way, at about three quarters of the size).
pub fn json(value: &impl serde::Serialize) -> anyhow::Result<()> {
    println!("{}", json_text(value, std::io::stdout().is_terminal())?);
    JSON_PRINTED.store(true, Ordering::Relaxed);
    Ok(())
}

/// `value` as JSON: indented when `pretty`, else on one line.
pub fn json_text(value: &impl serde::Serialize, pretty: bool) -> serde_json::Result<String> {
    if pretty {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    }
}

/// Has this command already printed its JSON result?
pub fn json_printed() -> bool {
    JSON_PRINTED.load(Ordering::Relaxed)
}

/// An error that says what to do next. `Display` is the message alone;
/// `auto` prints the hint on its own line (and as `hint` in `--json`).
#[derive(Debug)]
pub struct Hinted {
    pub message: String,
    pub hint: String,
}

impl std::fmt::Display for Hinted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Hinted {}

/// An error with a "what to do next" hint.
pub fn hinted(message: &str, hint: &str) -> anyhow::Error {
    Hinted {
        message: message.to_string(),
        hint: hint.to_string(),
    }
    .into()
}

/// The hint an error carries, if any.
pub fn hint_of(err: &anyhow::Error) -> Option<String> {
    err.chain()
        .find_map(|e| e.downcast_ref::<Hinted>())
        .map(|h| h.hint.clone())
}

/// A "what to do next" line under an error (stderr).
pub fn hint(text: &str) {
    eprintln!("  {} {}", muted("→"), text);
}

/// A `key  value` detail line.
pub fn kv(key: &str, value: &str) {
    println!("{}", kv_line(key, value, muted));
}

/// `  key          value`: the key padded by the columns it shows, not
/// by its length with colour codes (which left no padding at all).
fn kv_line(key: &str, value: &str, paint: impl Fn(&str) -> String) -> String {
    let pad = 12usize.saturating_sub(columns(key));
    format!("  {}{} {}", paint(key), " ".repeat(pad), value)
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
    println!("\n  {}", cyan(&format!("┌─ {title}")));
    for line in body.lines() {
        println!("  {} {}", cyan("│"), line);
    }
    println!("  {}", cyan("└─"));
}

/// Summary printed before a flow runs.
pub fn plan_header(plan: &Plan) {
    println!(
        "{} {} {} {}",
        accent("◆"),
        accent(&plan.flow),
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
            accent(&format!("[{index}/{total}]")),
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

/// How long ago `then_ms` was at `now_ms`, as people say it: "just now",
/// "5 min ago", "3 h ago", "2 d ago" (the UI, `auto note --list`, timers).
pub fn ago(then_ms: u64, now_ms: u64) -> String {
    let mins = now_ms.saturating_sub(then_ms) / 60_000;
    match mins {
        0 => "just now".into(),
        1..=59 => format!("{mins} min ago"),
        60..=2879 => format!("{} h ago", mins / 60),
        _ => format!("{} d ago", mins / 1440),
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    #[test]
    fn colour_needs_both_terminals_and_no_no_color() {
        assert!(super::wants_color(None, true, true));
        assert!(
            super::wants_color(Some(OsStr::new("")), true, true),
            "an empty NO_COLOR counts as unset"
        );
        assert!(!super::wants_color(Some(OsStr::new("1")), true, true));
        assert!(!super::wants_color(None, false, true), "stdout redirected");
        assert!(!super::wants_color(None, true, false), "stderr redirected");
    }

    /// Detail lines line up whether or not their key is painted.
    #[test]
    fn kv_lines_line_up_with_colour() {
        let paint = |t: &str| format!("\x1b[38;2;1;2;3m{t}\x1b[0m");
        let strip = |s: String| s.replace("\x1b[38;2;1;2;3m", "").replace("\x1b[0m", "");
        let plain = super::kv_line("model", "opus", |t: &str| t.to_string());
        assert_eq!(plain, "  model        opus");
        assert_eq!(strip(super::kv_line("model", "opus", paint)), plain);
        // Wide characters take two columns.
        assert_eq!(
            super::kv_line("翻訳", "x", |t: &str| t.to_string()),
            "  翻訳         x"
        );
    }

    #[test]
    fn ago_reads_like_a_person_would_say_it() {
        let min = 60_000;
        let at = 1_000_000_000_000;
        assert_eq!(super::ago(at, at + 59_000), "just now");
        assert_eq!(super::ago(at, at + 5 * min), "5 min ago");
        assert_eq!(super::ago(at, at + 3 * 60 * min), "3 h ago");
        assert_eq!(super::ago(at, at + 47 * 60 * min), "47 h ago");
        assert_eq!(super::ago(at, at + 3 * 1440 * min), "3 d ago");
        // A clock that went back is not "in the future".
        assert_eq!(super::ago(at + min, at), "just now");
    }
}
