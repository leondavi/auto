//! The Run dialog's own state: the file browser that picks targets, and
//! which part has the keyboard — the files, or one of the buttons.
//!
//! A newcomer can run with the arrows and enter alone: ↓ past the last
//! file (or tab) reaches the buttons, ←/→ choose one, enter presses it,
//! ↑ goes back to the files. ctrl+r / ctrl+d stay as shortcuts.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::browser::{FileBrowser, Outcome};

/// What has the keyboard in the Run dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Files,
    Run,
    DryRun,
    Cancel,
}

impl Focus {
    const BUTTONS: [Focus; 3] = [Focus::Run, Focus::DryRun, Focus::Cancel];

    fn button_index(self) -> Option<usize> {
        Focus::BUTTONS.iter().position(|f| *f == self)
    }

    /// Next part on tab (`step` 1) or shift+tab (`step` 3): files → Run →
    /// Dry run → Cancel → files.
    fn cycle(self, step: usize) -> Focus {
        let all = [Focus::Files, Focus::Run, Focus::DryRun, Focus::Cancel];
        let i = all.iter().position(|f| *f == self).unwrap_or(0);
        all[(i + step) % all.len()]
    }

    /// What pressing this button does.
    fn press(self) -> Outcome {
        match self {
            Focus::Run => Outcome::Run { dry_run: false },
            Focus::DryRun => Outcome::Run { dry_run: true },
            Focus::Cancel => Outcome::Cancel,
            Focus::Files => Outcome::Stay,
        }
    }
}

/// The Run dialog: targets browser plus focus.
#[derive(Debug, Clone)]
pub struct RunDialog {
    pub browser: FileBrowser,
    pub focus: Focus,
    /// The user tried to run while the run couldn't start: the reason is
    /// shown as an error rather than a hint.
    pub tried: bool,
}

impl RunDialog {
    pub fn new(browser: FileBrowser) -> RunDialog {
        RunDialog {
            browser,
            focus: Focus::Files,
            tried: false,
        }
    }

    pub fn on_buttons(&self) -> bool {
        self.focus != Focus::Files
    }

    /// One key (after the dialog's option shortcuts were handled).
    pub fn on_key(&mut self, key: KeyEvent) -> Outcome {
        match key.code {
            KeyCode::Tab => {
                self.focus = self.focus.cycle(1);
                return Outcome::Stay;
            }
            KeyCode::BackTab => {
                self.focus = self.focus.cycle(3);
                return Outcome::Stay;
            }
            _ => {}
        }
        if self.on_buttons() {
            self.on_button_key(key)
        } else {
            self.on_files_key(key)
        }
    }

    fn on_files_key(&mut self, key: KeyEvent) -> Outcome {
        let b = &self.browser;
        let last = b.state.selected().map(|i| i + 1) >= Some(b.visible.len());
        if key.code == KeyCode::Down && (last || b.visible.is_empty()) {
            self.focus = Focus::Run;
            return Outcome::Stay;
        }
        self.browser.on_key(key)
    }

    fn on_button_key(&mut self, key: KeyEvent) -> Outcome {
        let i = self.focus.button_index().unwrap_or(0);
        let n = Focus::BUTTONS.len();
        match key.code {
            KeyCode::Left => self.focus = Focus::BUTTONS[(i + n - 1) % n],
            KeyCode::Right => self.focus = Focus::BUTTONS[(i + 1) % n],
            KeyCode::Up => self.focus = Focus::Files,
            KeyCode::Enter | KeyCode::Char(' ') => return self.focus.press(),
            KeyCode::Down | KeyCode::Home | KeyCode::End => {}
            // Typing (and the browser's own shortcuts) go to the files.
            _ => {
                if !key.modifiers.contains(KeyModifiers::CONTROL) {
                    self.focus = Focus::Files;
                }
                return self.browser.on_key(key);
            }
        }
        Outcome::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn dialog(name: &str) -> RunDialog {
        let root: PathBuf =
            std::env::temp_dir().join(format!("auto-rundlg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.md"), "x").unwrap();
        RunDialog::new(FileBrowser::new(root.clone(), root))
    }

    /// ↓ past the last file reaches Run; ←/→ move between the buttons;
    /// enter presses the one in focus; ↑ goes back to the files.
    #[test]
    fn arrows_and_enter_reach_every_button() {
        let mut d = dialog("arrows");
        assert_eq!(d.on_key(key(KeyCode::Down)), Outcome::Stay);
        assert_eq!(d.focus, Focus::Run);
        d.on_key(key(KeyCode::Right));
        assert_eq!(d.focus, Focus::DryRun);
        assert_eq!(
            d.on_key(key(KeyCode::Enter)),
            Outcome::Run { dry_run: true }
        );
        d.on_key(key(KeyCode::Left));
        assert_eq!(
            d.on_key(key(KeyCode::Enter)),
            Outcome::Run { dry_run: false }
        );
        d.on_key(key(KeyCode::Left));
        assert_eq!(d.focus, Focus::Cancel, "wraps around");
        d.on_key(key(KeyCode::Up));
        assert_eq!(d.focus, Focus::Files);
        d.on_key(key(KeyCode::Tab));
        assert_eq!(d.focus, Focus::Run);
        d.on_key(key(KeyCode::BackTab));
        assert_eq!(d.focus, Focus::Files);
        // Typing on a button goes back to the files and filters them.
        d.focus = Focus::Cancel;
        d.on_key(key(KeyCode::Char('a')));
        assert_eq!((d.focus, d.browser.filter.as_str()), (Focus::Files, "a"));
    }
}
