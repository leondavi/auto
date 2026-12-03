//! Word wrapping the UI does itself, where ratatui's wrapping falls short:
//!
//! - [`lines`] / [`count`]: plain text in rows, so a dialog knows its exact
//!   height and can left-align what it shows.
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

/// How far the wrapped rows of `line` are indented: under the value of a
/// `key  value` row (a first span padded with two spaces), else under the
/// text after the line's leading spaces and bullet mark.
fn indent_of(line: &Line) -> usize {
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
