//! Text entry for the UI: a single-line input with a cursor, and parsing
//! of `key=value` variable lists typed in the chain builder.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A single-line text input with a cursor (measured in chars).
#[derive(Debug, Clone, Default)]
pub struct Input {
    pub value: String,
    pub cursor: usize,
}

impl Input {
    pub fn new(value: &str) -> Self {
        Input {
            value: value.to_string(),
            cursor: value.chars().count(),
        }
    }

    fn byte_at(&self, char_idx: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_idx)
            .map_or(self.value.len(), |(i, _)| i)
    }

    /// Insert pasted text at the cursor. The input is one line: line
    /// breaks and tabs become spaces, other control characters are dropped.
    pub fn insert(&mut self, text: &str) {
        let text = text.trim_end_matches(['\r', '\n']).replace("\r\n", " ");
        for c in text.chars() {
            let c = match c {
                '\n' | '\r' | '\t' => ' ',
                c if c.is_control() => continue,
                c => c,
            };
            let at = self.byte_at(self.cursor);
            self.value.insert(at, c);
            self.cursor += 1;
        }
    }

    /// Apply an editing key. Returns false if the key is not an edit key.
    pub fn edit(&mut self, key: KeyEvent) -> bool {
        let len = self.value.chars().count();
        match key.code {
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.value.clear();
                self.cursor = 0;
            }
            // Ctrl/Alt chords are shortcuts, never text.
            KeyCode::Char(_)
                if key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                return false
            }
            KeyCode::Char(c) => {
                let at = self.byte_at(self.cursor);
                self.value.insert(at, c);
                self.cursor += 1;
            }
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                let at = self.byte_at(self.cursor);
                self.value.remove(at);
            }
            KeyCode::Delete if self.cursor < len => {
                let at = self.byte_at(self.cursor);
                self.value.remove(at);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(len),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = len,
            KeyCode::Backspace | KeyCode::Delete => {}
            _ => return false,
        }
        true
    }
}

/// `out=deck.html theme="dark blue"` → pairs (quotes allow spaces).
pub fn parse_vars(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let Some(eq) = rest.find('=') else { break };
        let key = rest[..eq].trim().to_string();
        let after = &rest[eq + 1..];
        let (value, next) = if let Some(quoted) = after.strip_prefix('"') {
            match quoted.find('"') {
                Some(end) => (quoted[..end].to_string(), &quoted[end + 1..]),
                None => (quoted.to_string(), ""),
            }
        } else {
            let end = after.find(char::is_whitespace).unwrap_or(after.len());
            (after[..end].to_string(), &after[end..])
        };
        if !key.is_empty() && !key.contains(char::is_whitespace) {
            out.push((key, value));
        }
        rest = next.trim_start();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn parses_run_dialog_vars() {
        assert_eq!(
            parse_vars(r#"out=deck.html theme="dark blue"  n=1"#),
            [
                ("out".into(), "deck.html".into()),
                ("theme".into(), "dark blue".into()),
                ("n".into(), "1".into())
            ]
        );
        assert!(parse_vars("   ").is_empty());
    }

    #[test]
    fn input_edits_unicode_safely() {
        let mut input = Input::new("ab");
        input.edit(key(KeyCode::Left));
        input.edit(key(KeyCode::Char('é')));
        assert_eq!(input.value, "aéb");
        input.edit(key(KeyCode::Backspace));
        assert_eq!(input.value, "ab");
        input.edit(key(KeyCode::End));
        input.edit(key(KeyCode::Delete));
        assert_eq!(input.value, "ab");
    }

    #[test]
    fn paste_is_one_line_at_the_cursor() {
        let mut input = Input::new("ad");
        input.edit(key(KeyCode::Left));
        input.insert("b\r\nc\n");
        assert_eq!(input.value, "ab cd");
        assert_eq!(input.cursor, 4);
    }
}
