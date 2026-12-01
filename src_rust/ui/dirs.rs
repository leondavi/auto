//! The folder manager behind the Directories settings: an ordered list of
//! folders for flows, prompts or skills, with add (via the folder picker),
//! remove and reorder.

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::ListState;

use super::browser::{FileBrowser, Outcome};
use crate::config::DirKind;

/// What the dialog wants after a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirsOutcome {
    Stay,
    /// Save this list.
    Save(Vec<String>),
    Cancel,
}

#[derive(Debug, Clone)]
pub struct DirEditor {
    pub kind: DirKind,
    pub dirs: Vec<String>,
    pub state: ListState,
    /// Open while the user is choosing a folder to add.
    pub picker: Option<Box<FileBrowser>>,
    /// Folder the picker opens in (the auto home).
    start: PathBuf,
    pub error: Option<String>,
}

impl DirEditor {
    pub fn new(kind: DirKind, dirs: Vec<String>, start: PathBuf) -> DirEditor {
        let mut state = ListState::default();
        state.select((!dirs.is_empty()).then_some(0));
        DirEditor {
            kind,
            dirs,
            state,
            picker: None,
            start,
            error: None,
        }
    }

    pub fn selected(&self) -> Option<usize> {
        self.state.selected().filter(|i| *i < self.dirs.len())
    }

    pub fn select(&mut self, idx: usize) {
        if idx < self.dirs.len() {
            self.state.select(Some(idx));
        }
    }

    pub fn move_by(&mut self, delta: isize) {
        if self.dirs.is_empty() {
            return;
        }
        let cur = self.selected().unwrap_or(0) as isize;
        self.state.select(Some(
            (cur + delta).clamp(0, self.dirs.len() as isize - 1) as usize
        ));
    }

    pub fn open_picker(&mut self) {
        self.error = None;
        self.picker = Some(Box::new(FileBrowser::folder_picker(
            self.start.clone(),
            self.start.clone(),
        )));
    }

    /// Add a folder (already in its storable form), skipping duplicates.
    pub fn add(&mut self, dir: String) {
        if let Some(i) = self.dirs.iter().position(|d| *d == dir) {
            self.state.select(Some(i));
            self.error = Some(format!("{dir} is already in the list"));
            return;
        }
        self.dirs.push(dir);
        self.state.select(Some(self.dirs.len() - 1));
    }

    pub fn remove_selected(&mut self) {
        if let Some(i) = self.selected() {
            self.dirs.remove(i);
            let len = self.dirs.len();
            self.state.select((len > 0).then(|| i.min(len - 1)));
        }
    }

    /// Move the selected folder up (-1) or down (+1) in search order.
    pub fn shift_selected(&mut self, delta: isize) {
        let Some(i) = self.selected() else { return };
        let j = i as isize + delta;
        if j < 0 || j as usize >= self.dirs.len() {
            return;
        }
        self.dirs.swap(i, j as usize);
        self.state.select(Some(j as usize));
    }

    /// Handle a key. `storable` converts a picked folder to its config form.
    pub fn on_key(
        &mut self,
        key: KeyEvent,
        storable: impl Fn(&std::path::Path) -> String,
    ) -> DirsOutcome {
        if let Some(picker) = self.picker.as_mut() {
            match picker.on_key(key) {
                Outcome::Stay => {}
                Outcome::Cancel => self.picker = None,
                Outcome::Run { .. } => {
                    let dir = storable(&picker.dir);
                    self.picker = None;
                    self.add(dir);
                }
            }
            return DirsOutcome::Stay;
        }

        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => return DirsOutcome::Cancel,
            KeyCode::Enter | KeyCode::Char('s') if !self.dirs.is_empty() => {
                return DirsOutcome::Save(self.dirs.clone());
            }
            KeyCode::Enter | KeyCode::Char('s') => {
                self.error = Some("add at least one folder".into())
            }
            KeyCode::Char('a') | KeyCode::Char('+') | KeyCode::Insert => self.open_picker(),
            KeyCode::Char('d') | KeyCode::Char('-') | KeyCode::Delete | KeyCode::Backspace => {
                self.remove_selected()
            }
            KeyCode::Up if shift || ctrl => self.shift_selected(-1),
            KeyCode::Down if shift || ctrl => self.shift_selected(1),
            KeyCode::Char('K') => self.shift_selected(-1),
            KeyCode::Char('J') => self.shift_selected(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_by(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_by(1),
            _ => {}
        }
        DirsOutcome::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn add_reorder_remove_save() {
        let mut e = DirEditor::new(DirKind::Flows, vec!["flows".into()], PathBuf::from("/"));
        e.add("team".into());
        e.add("team".into()); // duplicate is refused
        assert_eq!(e.dirs, ["flows", "team"]);
        e.on_key(key(KeyCode::Char('K')), |_| String::new());
        assert_eq!(e.dirs, ["team", "flows"]);
        e.on_key(key(KeyCode::Char('d')), |_| String::new());
        assert_eq!(e.dirs, ["flows"]);
        assert_eq!(
            e.on_key(key(KeyCode::Enter), |_| String::new()),
            DirsOutcome::Save(vec!["flows".into()])
        );
        e.on_key(key(KeyCode::Char('d')), |_| String::new());
        assert_eq!(
            e.on_key(key(KeyCode::Enter), |_| String::new()),
            DirsOutcome::Stay
        );
    }
}
