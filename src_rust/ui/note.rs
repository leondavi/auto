//! The note editor: a multi-line text box for an instruction to the agent
//! (`--note`), used by the Run wizard (its Note setting) and when
//! continuing a run.
//!
//! - Text wraps at word boundaries and every line shows: the box grows to
//!   [`MAX_ROWS`] lines, then scrolls with the cursor.
//! - ←/→/↑/↓, home and end move the cursor; ↑/↓ keep the column.
//! - enter confirms, esc goes back, ctrl+u clears.
//! - alt+enter or ctrl+j start a new line; pasted text is inserted as is
//!   (with bracketed paste on, a multi-line paste never confirms).

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

use super::dialogs::{buttons, frame_dialog};
use super::mouse::{key, Hits};
use super::theme;

/// Lines the box shows before it scrolls.
pub const MAX_ROWS: usize = 6;

/// What a key did to the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteOutcome {
    Stay,
    /// enter: use the text.
    Confirm,
    /// esc: leave it as it was.
    Back,
}

/// A multi-line text with a cursor (a char index into it).
#[derive(Debug, Clone, Default)]
pub struct NoteEditor {
    chars: Vec<char>,
    cursor: usize,
    /// First row shown (kept so the cursor stays visible).
    scroll: usize,
    /// Column ↑/↓ aim for, kept across several of them.
    goal: Option<usize>,
    /// The box's inner width when last drawn (↑/↓, home and end move by
    /// rows on screen).
    width: u16,
}

/// One row on screen: chars `start..end` of the text. A row that wraps
/// (`soft`) ends with the space it broke at; a row that ends a line of the
/// text ends just before its newline (or at the end of the text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub start: usize,
    pub end: usize,
    pub soft: bool,
}

impl Row {
    /// Last column the cursor may take on this row.
    fn last_col(self) -> usize {
        let len = self.end - self.start;
        if self.soft {
            len.saturating_sub(1)
        } else {
            len
        }
    }
}

impl NoteEditor {
    pub fn new(text: &str) -> NoteEditor {
        let chars: Vec<char> = text.chars().collect();
        NoteEditor {
            cursor: chars.len(),
            chars,
            ..NoteEditor::default()
        }
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    #[cfg(test)]
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Insert text at the cursor (typed or pasted). Line endings become
    /// `\n`, tabs a space, other control characters are dropped.
    pub fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let clean = text.chars().filter_map(|c| match c {
            '\n' => Some('\n'),
            '\t' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        });
        for c in clean {
            self.chars.insert(self.cursor, c);
            self.cursor += 1;
        }
        self.goal = None;
    }

    /// Apply one key, with rows as last drawn.
    pub fn on_key(&mut self, key: KeyEvent) -> NoteOutcome {
        let width = if self.width == 0 { 70 } else { self.width };
        self.on_key_in(key, width)
    }

    /// Apply one key; `width` is the box's inner width (for ↑/↓, home, end).
    pub fn on_key_in(&mut self, key: KeyEvent, width: u16) -> NoteOutcome {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key
            .modifiers
            .intersects(KeyModifiers::ALT | KeyModifiers::SHIFT);
        let vertical = matches!(key.code, KeyCode::Up | KeyCode::Down);
        if !vertical {
            self.goal = None;
        }
        match key.code {
            KeyCode::Enter if alt || ctrl => self.insert("\n"),
            KeyCode::Char('j') if ctrl => self.insert("\n"),
            KeyCode::Enter => return NoteOutcome::Confirm,
            KeyCode::Esc => return NoteOutcome::Back,
            KeyCode::Char('u') if ctrl => *self = NoteEditor::default(),
            KeyCode::Char(_) if ctrl || key.modifiers.contains(KeyModifiers::ALT) => {}
            KeyCode::Char(c) => self.insert(&c.to_string()),
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.chars.remove(self.cursor);
            }
            KeyCode::Delete if self.cursor < self.chars.len() => {
                self.chars.remove(self.cursor);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.chars.len()),
            KeyCode::Up => self.move_rows(-1, width),
            KeyCode::Down => self.move_rows(1, width),
            KeyCode::Home => {
                let (row, _) = self.position(width);
                self.cursor = self.rows(width)[row].start;
            }
            KeyCode::End => {
                let (row, _) = self.position(width);
                let r = self.rows(width)[row];
                self.cursor = r.start + r.last_col();
            }
            _ => {}
        }
        NoteOutcome::Stay
    }

    fn move_rows(&mut self, delta: isize, width: u16) {
        let rows = self.rows(width);
        let (row, col) = self.position(width);
        let goal = *self.goal.get_or_insert(col);
        let target = row as isize + delta;
        if target < 0 {
            self.cursor = 0;
            return;
        }
        let Some(r) = rows.get(target as usize) else {
            self.cursor = self.chars.len();
            return;
        };
        self.cursor = r.start + goal.min(r.last_col());
    }

    /// The text laid out in rows `width` wide (always at least one row).
    /// One column is kept free so the cursor fits after a full row.
    pub fn rows(&self, width: u16) -> Vec<Row> {
        let width = (width as usize).saturating_sub(1).max(1);
        let mut rows = Vec::new();
        let mut start = 0;
        for (i, c) in self
            .chars
            .iter()
            .enumerate()
            .chain([(self.chars.len(), &'\n')])
        {
            if *c == '\n' {
                wrap_line(&self.chars, start, i, width, &mut rows);
                start = i + 1;
            }
        }
        rows
    }

    /// The cursor's (row, column).
    pub fn position(&self, width: u16) -> (usize, usize) {
        let rows = self.rows(width);
        for (i, r) in rows.iter().enumerate() {
            let inside = self.cursor < r.end || (!r.soft && self.cursor == r.end);
            if self.cursor >= r.start && inside {
                return (i, self.cursor - r.start);
            }
        }
        let last = rows.len() - 1;
        (last, self.cursor.saturating_sub(rows[last].start))
    }

    /// Rows to draw for this width: all of them up to [`MAX_ROWS`].
    pub fn height(&self, width: u16) -> u16 {
        self.rows(width).len().clamp(1, MAX_ROWS) as u16
    }

    /// The first row to show so the cursor's row is visible in `shown` rows.
    fn scroll_to_cursor(&mut self, width: u16, shown: usize) -> usize {
        let (row, _) = self.position(width);
        let shown = shown.max(1);
        if row < self.scroll {
            self.scroll = row;
        } else if row >= self.scroll + shown {
            self.scroll = row + 1 - shown;
        }
        self.scroll
    }
}

/// Break chars `start..end` (one line of the text, no newline in it) into
/// rows at most `width` columns wide (a CJK character or an emoji takes
/// two), at a space where there is one.
fn wrap_line(chars: &[char], mut start: usize, end: usize, width: usize, rows: &mut Vec<Row>) {
    let cols = |c: char| unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
    loop {
        // The first char past the row's room, if the line goes that far.
        let mut used = 0;
        let mut limit = None;
        for (j, &c) in chars.iter().enumerate().take(end).skip(start) {
            used += cols(c);
            if used > width {
                limit = Some(j.max(start + 1));
                break;
            }
        }
        // (A char wider than the row takes one of its own.)
        let Some(limit) = limit.filter(|&l| l < end) else {
            break;
        };
        let cut = (start + 1..=limit)
            .rev()
            .find(|&j| chars[j - 1] == ' ')
            .unwrap_or(limit);
        rows.push(Row {
            start,
            end: cut,
            soft: true,
        });
        start = cut;
    }
    rows.push(Row {
        start,
        end,
        soft: false,
    });
}

/// The note dialog: what the note is for, the box, the keys, and the
/// enter / esc buttons labelled for what they do here.
pub fn draw(
    frame: &mut Frame,
    hits: &mut Hits,
    title: &str,
    help: &str,
    editor: &mut NoteEditor,
    (enter, esc): (&str, &str),
) {
    let screen = frame.area();
    let width = screen.width.saturating_sub(4).clamp(20, 76);
    let text_width = width.saturating_sub(2);
    let help_lines = super::wrap::count(help, text_width).clamp(1, 6) as u16;
    let box_width = text_width.saturating_sub(2);
    let rows = editor.height(box_width);
    let inner = frame_dialog(frame, hits, title, width, help_lines + rows + 6);
    let [help_area, field, keys, buttons_row] = Layout::vertical([
        Constraint::Length(help_lines),
        Constraint::Length(rows + 2),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(
        Paragraph::new(help)
            .style(theme::muted())
            .wrap(Wrap { trim: true }),
        help_area,
    );

    let block = theme::panel("", true);
    let area = block.inner(field);
    frame.render_widget(block, field);
    editor.width = area.width;
    let all = editor.rows(area.width);
    let top = editor.scroll_to_cursor(area.width, area.height as usize);
    let chars = &editor.chars;
    let lines: Vec<Line> = all
        .iter()
        .skip(top)
        .take(area.height as usize)
        .map(|r| Line::from(chars[r.start..r.end].iter().collect::<String>()))
        .collect();
    frame.render_widget(Paragraph::new(lines).style(theme::accent_light()), area);
    let (row, col) = editor.position(area.width);
    if area.width > 0 && area.height > 0 && row >= top {
        let y = area.y + ((row - top) as u16).min(area.height - 1);
        // The cursor's column on screen: wide characters take two.
        let start = all.get(row).map_or(0, |r| r.start);
        let cols: String = chars[start..(start + col).min(chars.len())]
            .iter()
            .collect();
        let x = area.x + (super::wrap::width(&cols) as u16).min(area.width - 1);
        frame.set_cursor_position((x, y));
    }
    if all.len() > area.height as usize {
        let more = format!(" line {} of {} ", row + 1, all.len());
        let w = (more.chars().count() as u16).min(field.width);
        let at = ratatui::layout::Rect::new(field.right().saturating_sub(w + 1), field.y, w, 1)
            .intersection(field);
        frame.render_widget(Paragraph::new(more).style(theme::faint()), at);
    }

    frame.render_widget(
        Paragraph::new(" alt+enter or ctrl+j: new line · ctrl+u: clear").style(theme::faint()),
        keys,
    );
    buttons(
        frame,
        hits,
        buttons_row,
        &[
            (enter, key(KeyCode::Enter), true),
            (esc, key(KeyCode::Esc), false),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn typed(text: &str) -> NoteEditor {
        let mut e = NoteEditor::default();
        for c in text.chars() {
            e.on_key_in(k(KeyCode::Char(c)), 20);
        }
        e
    }

    #[test]
    fn wraps_at_spaces_and_keeps_every_char() {
        let e = NoteEditor::new("one two three four five six");
        // Width 12 leaves 11 columns of text.
        let rows = e.rows(12);
        let text: Vec<String> = rows
            .iter()
            .map(|r| e.chars[r.start..r.end].iter().collect())
            .collect();
        assert_eq!(text, ["one two ", "three four ", "five six"]);
        assert_eq!(text.concat(), e.text());
        // A word longer than the row is broken.
        let e = NoteEditor::new(&"x".repeat(25));
        assert_eq!(e.rows(11).len(), 3);
        assert_eq!(NoteEditor::default().rows(0).len(), 1);
    }

    /// Wide characters (CJK, emoji) take two columns: a row of them
    /// never runs past the box, and the cursor is drawn after them.
    #[test]
    fn wide_characters_wrap_by_columns() {
        let e = NoteEditor::new(&"翻訳".repeat(10));
        let rows = e.rows(12);
        for r in &rows {
            let text: String = e.chars[r.start..r.end].iter().collect();
            assert!(super::super::wrap::width(&text) <= 11, "{text:?}");
        }
        let all: String = rows
            .iter()
            .map(|r| e.chars[r.start..r.end].iter().collect::<String>())
            .collect();
        assert_eq!(all, e.text(), "every char kept");
        // A row narrower than one wide char still moves on.
        assert_eq!(NoteEditor::new("翻訳").rows(2).len(), 2);

        use ratatui::{backend::TestBackend, Terminal};
        let mut term = Terminal::new(TestBackend::new(60, 20)).unwrap();
        let mut e = NoteEditor::new("翻訳する");
        term.draw(|f| {
            draw(
                f,
                &mut Hits::default(),
                "Note",
                "help",
                &mut e,
                ("OK", "Back"),
            );
        })
        .unwrap();
        let buf = term.backend().buffer().clone();
        let row = (0..20)
            .find(|&y| (0..60).any(|x| buf[(x, y)].symbol() == "翻"))
            .expect("the note is drawn");
        let first = (0..60).find(|&x| buf[(x, row)].symbol() == "翻").unwrap();
        term.backend_mut().assert_cursor_position((first + 8, row));
    }

    #[test]
    fn newlines_and_cursor_movement() {
        let mut e = typed("first line");
        e.on_key_in(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT), 20);
        e.on_key_in(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL), 20);
        for c in "third".chars() {
            e.on_key_in(k(KeyCode::Char(c)), 20);
        }
        assert_eq!(e.text(), "first line\n\nthird");
        assert_eq!(e.position(20), (2, 5));
        e.on_key_in(k(KeyCode::Up), 20);
        assert_eq!(e.position(20), (1, 0), "an empty line");
        e.on_key_in(k(KeyCode::Up), 20);
        assert_eq!(e.position(20), (0, 5), "keeps the column it aimed for");
        e.on_key_in(k(KeyCode::End), 20);
        assert_eq!(e.position(20), (0, 10));
        e.on_key_in(k(KeyCode::Home), 20);
        assert_eq!(e.cursor(), 0);
        e.on_key_in(k(KeyCode::Right), 20);
        e.on_key_in(k(KeyCode::Char('X')), 20);
        assert_eq!(e.text(), "fXirst line\n\nthird");
        e.on_key_in(k(KeyCode::Down), 20);
        e.on_key_in(k(KeyCode::Down), 20);
        assert_eq!(e.position(20), (2, 2));
        e.on_key_in(k(KeyCode::Down), 20);
        assert_eq!(
            e.cursor(),
            e.text().chars().count(),
            "↓ on the last row: end"
        );
        assert_eq!(e.on_key_in(k(KeyCode::Enter), 20), NoteOutcome::Confirm);
        assert_eq!(e.on_key_in(k(KeyCode::Esc), 20), NoteOutcome::Back);
        e.on_key_in(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL), 20);
        assert_eq!(e.text(), "");
    }

    #[test]
    fn paste_inserts_lines_at_the_cursor() {
        let mut e = typed("ab");
        e.on_key_in(k(KeyCode::Left), 20);
        e.insert("1\r\n2\t3\u{7}");
        let mut f = NoteEditor::new("x");
        assert_eq!(f.on_key(k(KeyCode::Enter)), NoteOutcome::Confirm);
        assert_eq!(e.text(), "a1\n2 3b");
        assert_eq!(e.cursor(), 6);
    }

    #[test]
    fn grows_to_six_rows_then_scrolls() {
        let mut e = NoteEditor::new(&"word ".repeat(40));
        assert_eq!(e.height(20), MAX_ROWS as u16);
        let top = e.scroll_to_cursor(20, MAX_ROWS);
        let (row, _) = e.position(20);
        assert!(row >= top && row < top + MAX_ROWS, "{row} {top}");
        e.on_key_in(k(KeyCode::Home), 20);
        for _ in 0..20 {
            e.on_key_in(k(KeyCode::Up), 20);
        }
        assert_eq!(e.scroll_to_cursor(20, MAX_ROWS), 0);
        assert_eq!(NoteEditor::new("short").height(20), 1);
    }
}
