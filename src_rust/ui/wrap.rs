//! Word wrapping the UI does itself, where ratatui's wrapping falls short:
//!
//! - [`lines`] / [`count`]: plain text in rows, so a dialog knows its exact
//!   height and can left-align what it shows.
//! - [`fit_head`] / [`fit_tail`]: text cut to a number of columns (not
//!   characters, so CJK and emoji fit too), with an ellipsis.
//! - [`hanging`]: a styled line whose wrapped rows keep its indent (a
//!   `key  value` row continues under the value, a `✓ name` bullet under
//!   the name), for the details pane.

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

fn char_width(c: char) -> usize {
    c.width().unwrap_or(0)
}

fn str_width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

/// Columns `s` takes on screen (a CJK character or an emoji takes two).
pub fn width(s: &str) -> usize {
    str_width(s)
}

/// The head of `s` in at most `max` columns, ending in `…` when cut.
pub fn fit_head(s: &str, max: usize) -> String {
    if str_width(s) <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let w = char_width(c);
        if used + w > max - 1 {
            break;
        }
        out.push(c);
        used += w;
    }
    out.push('…');
    out
}

/// The tail of `s` in at most `max` columns, starting with `…` when cut
/// (for paths, whose end matters most).
pub fn fit_tail(s: &str, max: usize) -> String {
    if str_width(s) <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut tail = Vec::new();
    let mut used = 0;
    for c in s.chars().rev() {
        let w = char_width(c);
        if used + w > max - 1 {
            break;
        }
        tail.push(c);
        used += w;
    }
    std::iter::once('…').chain(tail.into_iter().rev()).collect()
}

/// What a one-line text box `width` columns wide shows of `value` with
/// the cursor (a char index) in view: the visible text and the cursor's
/// column in it. Counted in columns, so wide characters (CJK, emoji)
/// neither push the text past the box nor put the cursor in the wrong
/// place; one column is kept for the cursor after the last character.
pub fn input_window(value: &str, cursor: usize, width: usize) -> (String, usize) {
    let chars: Vec<char> = value.chars().collect();
    let cursor = cursor.min(chars.len());
    if width == 0 {
        return (String::new(), 0);
    }
    let mut start = cursor;
    let mut before = 0;
    while start > 0 && before + char_width(chars[start - 1]) < width {
        start -= 1;
        before += char_width(chars[start]);
    }
    let mut shown = String::new();
    let mut used = 0;
    for &c in &chars[start..] {
        let w = char_width(c);
        if used + w > width {
            break;
        }
        shown.push(c);
        used += w;
    }
    (shown, before)
}

/// `text` cut into rows of at most `width` columns, breaking anywhere
/// (a text box that shows every character), with the cursor's (row,
/// column). A wide character that would straddle the edge starts the
/// next row.
pub fn char_rows(text: &str, cursor: usize, width: usize) -> (Vec<String>, (usize, usize)) {
    let width = width.max(1);
    let mut rows = vec![String::new()];
    let mut used = 0;
    let mut at = (0, 0);
    for (i, c) in text.chars().enumerate() {
        let w = char_width(c);
        if used + w > width && used > 0 {
            rows.push(String::new());
            used = 0;
        }
        if i == cursor {
            at = (rows.len() - 1, used);
        }
        if let Some(row) = rows.last_mut() {
            row.push(c);
        }
        used += w;
    }
    if cursor >= text.chars().count() {
        // After the last character; a full row puts it on the next one.
        at = if used >= width {
            (rows.len(), 0)
        } else {
            (rows.len() - 1, used)
        };
    }
    (rows, at)
}

/// `text` word-wrapped in rows at most `width` wide (at least one row;
/// newlines start a row; a word longer than a row is broken).
pub fn lines(text: &str, width: u16) -> Vec<String> {
    let width = (width as usize).max(1);
    let mut out = Vec::new();
    for hard in text.split('\n') {
        let mut row = String::new();
        let mut used = 0;
        for word in hard.split_whitespace() {
            let w = str_width(word);
            if used > 0 && used + 1 + w <= width {
                row.push(' ');
                row.push_str(word);
                used += 1 + w;
                continue;
            }
            if used > 0 {
                out.push(std::mem::take(&mut row));
                used = 0;
            }
            for c in word.chars() {
                let cw = char_width(c);
                if used + cw > width && used > 0 {
                    out.push(std::mem::take(&mut row));
                    used = 0;
                }
                row.push(c);
                used += cw;
            }
        }
        out.push(row);
    }
    out
}

/// Rows [`lines`] takes.
pub fn count(text: &str, width: u16) -> usize {
    lines(text, width).len()
}

/// Bullet marks a wrapped row continues after.
const MARKS: [&str; 9] = ["✓ ", "✗ ", "· ", "• ", "- ", "* ", "│ ", "→ ", "▸ "];

/// How far the wrapped rows of `line` are indented: under the text after a
/// key cap, under the value of a `key  value` row (a first span padded
/// with two spaces), else under the text after the line's leading spaces
/// and bullet mark.
fn indent_of(line: &Line) -> usize {
    // `   n   text`: after a key cap (a span with a background), under the text.
    if let [lead, cap, rest, ..] = line.spans.as_slice() {
        if lead.content.trim().is_empty() && cap.style.bg.is_some() && rest.content.starts_with(' ')
        {
            let pad = rest.content.len() - rest.content.trim_start().len();
            return str_width(&lead.content) + str_width(&cap.content) + pad;
        }
    }
    if line.spans.len() > 1 {
        let first = &line.spans[0].content;
        if first.ends_with("  ") && !first.trim().is_empty() {
            return str_width(first);
        }
    }
    let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
    let body = text.trim_start();
    let lead = str_width(&text[..text.len() - body.len()]);
    let mark = MARKS
        .iter()
        .find(|m| body.starts_with(*m))
        .map_or(0, |m| str_width(m));
    lead + mark
}

/// One styled cell of a line.
type Cell = (char, Style);

/// `line` in rows at most `width` wide; rows after the first are indented
/// like the line's text (see [`indent_of`]). A line that fits is returned
/// as it is.
pub fn hanging(line: &Line<'static>, width: u16) -> Vec<Line<'static>> {
    let width = width as usize;
    if width == 0 || line.width() <= width {
        return vec![line.clone()];
    }
    let indent = indent_of(line).min(width / 2);
    let cells: Vec<Cell> = line
        .spans
        .iter()
        .flat_map(|s| {
            let style = line.style.patch(s.style);
            s.content.chars().map(move |c| (c, style))
        })
        .collect();
    let mut rows = Rows::new(width, indent);
    for token in tokens(&cells) {
        rows.add(token);
    }
    rows.finish().into_iter().map(to_line).collect()
}

/// Runs of spaces and runs of everything else.
fn tokens(cells: &[Cell]) -> Vec<&[Cell]> {
    let mut out = Vec::new();
    let mut start = 0;
    for i in 1..=cells.len() {
        let boundary = i == cells.len() || (cells[i].0 == ' ') != (cells[i - 1].0 == ' ');
        if boundary {
            out.push(&cells[start..i]);
            start = i;
        }
    }
    out
}

/// Rows being filled, greedily.
struct Rows {
    width: usize,
    indent: usize,
    done: Vec<Vec<Cell>>,
    row: Vec<Cell>,
    used: usize,
}

impl Rows {
    fn new(width: usize, indent: usize) -> Rows {
        Rows {
            width,
            indent,
            done: Vec::new(),
            row: Vec::new(),
            used: 0,
        }
    }

    /// Only the indent so far on a continued row.
    fn fresh(&self) -> bool {
        !self.done.is_empty() && self.used == self.indent
    }

    fn add(&mut self, token: &[Cell]) {
        let w: usize = token.iter().map(|(c, _)| char_width(*c)).sum();
        let space = token.first().is_some_and(|(c, _)| *c == ' ');
        if space {
            if !self.fresh() && self.used + w <= self.width {
                self.push_cells(token);
            } else if !self.fresh() {
                self.break_row();
            }
            return;
        }
        // A word that fits on a row of its own starts one; a longer one
        // (a path) is broken where it stands.
        let fits_a_row = w <= self.width - self.indent;
        if self.used + w > self.width && !self.fresh() && self.used > 0 && fits_a_row {
            self.break_row();
        }
        for cell in token {
            let cw = char_width(cell.0);
            if self.used + cw > self.width && !self.fresh() {
                self.break_row();
            }
            self.row.push(*cell);
            self.used += cw;
        }
    }

    fn push_cells(&mut self, cells: &[Cell]) {
        self.row.extend_from_slice(cells);
        self.used += cells.iter().map(|(c, _)| char_width(*c)).sum::<usize>();
    }

    /// End this row (without its trailing spaces) and start an indented one.
    fn break_row(&mut self) {
        while self.row.last().is_some_and(|(c, _)| *c == ' ') {
            self.row.pop();
        }
        self.done.push(std::mem::take(&mut self.row));
        self.row = vec![(' ', Style::default()); self.indent];
        self.used = self.indent;
    }

    fn finish(mut self) -> Vec<Vec<Cell>> {
        if !self.fresh() || self.done.is_empty() {
            self.done.push(self.row);
        }
        self.done
    }
}

/// Cells back into a line, one span per run of the same style.
fn to_line(cells: Vec<Cell>) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut text = String::new();
    let mut style: Option<Style> = None;
    for (c, s) in cells {
        if style.is_some_and(|cur| cur != s) {
            spans.push(Span::styled(
                std::mem::take(&mut text),
                style.unwrap_or_default(),
            ));
        }
        style = Some(s);
        text.push(c);
    }
    if !text.is_empty() {
        spans.push(Span::styled(text, style.unwrap_or_default()));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|l| l.to_string()).collect()
    }

    /// Cut by columns, not characters: wide characters (CJK, emoji) take
    /// two, so they fit too, ellipsis included.
    #[test]
    fn fit_counts_columns() {
        assert_eq!(fit_head("short", 10), "short");
        assert_eq!(fit_head("abcdefgh", 5), "abcd…");
        assert_eq!(fit_tail("/a/b/c/file.md", 8), "…file.md");
        assert_eq!(fit_head("翻訳する文書", 7), "翻訳す…");
        assert_eq!(width(&fit_head("翻訳する文書", 7)), 7);
        assert_eq!(fit_tail("文書/翻訳.md", 8), "…翻訳.md");
        assert!(width(&fit_tail("文書/翻訳.md", 8)) <= 8);
        assert_eq!(fit_head("anything", 0), "");
        assert_eq!(fit_head("ab", 1), "…");
    }

    #[test]
    fn a_key_cap_line_continues_under_its_text() {
        use ratatui::style::Color;
        let line = Line::from(vec![
            Span::raw("   "),
            Span::styled(" n ", Style::new().bg(Color::Blue)),
            Span::raw("  describe a flow in plain words"),
        ]);
        let rows = text(&hanging(&line, 24));
        assert_eq!(rows[0], "    n   describe a flow");
        assert!(rows[1].starts_with("        in"), "{rows:?}");
    }

    /// A text box scrolls by columns: wide characters stay inside it and
    /// the cursor sits right after the character before it.
    #[test]
    fn input_windows_count_columns() {
        assert_eq!(input_window("abc", 3, 10), ("abc".into(), 3));
        assert_eq!(input_window("abcdef", 6, 4), ("def".into(), 3));
        assert_eq!(input_window("abcdef", 0, 4), ("abcd".into(), 0));
        let (shown, col) = input_window("翻訳する文書です", 8, 9);
        assert!(width(&shown) <= 9, "{shown}");
        assert_eq!(col, 8, "after four wide chars: {shown}");
        assert_eq!(shown, "文書です");
        let (shown, col) = input_window("翻訳する", 1, 10);
        assert_eq!((shown.as_str(), col), ("翻訳する", 2));
        assert_eq!(input_window("x", 1, 0), (String::new(), 0));
    }

    #[test]
    fn char_rows_count_columns() {
        let (rows, at) = char_rows("abcdef", 6, 4);
        assert_eq!(rows, ["abcd", "ef"]);
        assert_eq!(at, (1, 2));
        let (rows, at) = char_rows("翻訳する文", 5, 5);
        assert_eq!(rows, ["翻訳", "する", "文"]);
        assert!(rows.iter().all(|r| width(r) <= 5));
        assert_eq!(at, (2, 2));
        assert_eq!(char_rows("abcd", 4, 4).1, (1, 0), "a full row: next row");
        assert_eq!(char_rows("", 0, 4), (vec![String::new()], (0, 0)));
    }

    #[test]
    fn plain_lines_wrap_at_words() {
        assert_eq!(lines("", 10), [""]);
        assert_eq!(lines("one two three", 10), ["one two", "three"]);
        assert_eq!(lines(&"x".repeat(25), 10).len(), 3);
        assert_eq!(lines("a\nb", 10), ["a", "b"]);
        assert_eq!(count("ab", 0), 2, "no width: a char per row");
    }

    /// A description, a `key  value` row and a bullet keep their indent.
    #[test]
    fn wrapped_rows_keep_the_indent() {
        let desc = Line::from(" Design, build and audit a small game");
        assert_eq!(
            text(&hanging(&desc, 20)),
            [" Design, build and", " audit a small game"]
        );
        let kv = Line::from(vec![
            Span::raw("   files     "),
            Span::raw("docs/a.md, docs/b.md, README.md"),
        ]);
        assert_eq!(
            text(&hanging(&kv, 34)),
            [
                "   files     docs/a.md, docs/b.md,",
                "             README.md"
            ]
        );
        let bullet = Line::from(vec![
            Span::raw("   ✓ "),
            Span::raw("skill  Conventions for games in Erlang"),
        ]);
        assert_eq!(
            text(&hanging(&bullet, 30)),
            ["   ✓ skill  Conventions for", "     games in Erlang"]
        );
        // Fits: unchanged. No width: unchanged.
        assert_eq!(hanging(&desc, 80), std::slice::from_ref(&desc));
        assert_eq!(hanging(&desc, 0), [desc]);
        // A very narrow pane never loops or panics.
        let long = Line::from("   key       ".to_string() + &"y".repeat(50));
        for w in 1..20 {
            assert!(!hanging(&long, w).is_empty());
        }
    }
}
