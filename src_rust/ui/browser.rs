//! The file browser shown when running a flow from the UI: navigate
//! folders, filter by typing, and mark any number of files or folders as
//! targets (the folder being browsed too, from its "this folder" row or
//! with `.`) — with the keyboard or the mouse.

use std::fs;
use std::path::{Path, PathBuf};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::ListState;

use crate::config::expand_tilde;

/// One row of the listing.
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    /// The synthetic `..` row.
    pub is_parent: bool,
    /// The synthetic "this folder" row: marks the folder being browsed.
    pub is_here: bool,
}

impl Entry {
    /// A real file or folder of the listing (not `..` or "this folder").
    pub fn is_real(&self) -> bool {
        !self.is_parent && !self.is_here
    }
}

/// What the dialog should do after a key or click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Run { dry_run: bool },
    Cancel,
}

/// Browser state: current folder, filter, selection and marked targets.
#[derive(Debug, Clone)]
pub struct FileBrowser {
    pub dir: PathBuf,
    /// Base for showing marked paths relatively (where the UI started).
    pub base: PathBuf,
    all: Vec<Entry>,
    /// Entries matching the filter, in display order.
    pub visible: Vec<Entry>,
    pub filter: String,
    pub show_hidden: bool,
    pub state: ListState,
    pub marked: Vec<PathBuf>,
    pub error: Option<String>,
    /// Folder-picking mode: only folders are listed and nothing is marked;
    /// the dialog uses the folder currently shown.
    pub pick_dir: bool,
}

impl FileBrowser {
    pub fn new(dir: PathBuf, base: PathBuf) -> FileBrowser {
        let mut b = FileBrowser {
            dir,
            base,
            all: Vec::new(),
            visible: Vec::new(),
            filter: String::new(),
            show_hidden: false,
            state: ListState::default(),
            marked: Vec::new(),
            error: None,
            pick_dir: false,
        };
        b.refresh();
        b
    }

    /// A browser that picks a folder instead of marking files.
    pub fn folder_picker(dir: PathBuf, base: PathBuf) -> FileBrowser {
        let mut b = FileBrowser::new(dir, base);
        b.pick_dir = true;
        b.refresh();
        b
    }

    /// Re-read the current folder.
    pub fn refresh(&mut self) {
        self.error = None;
        self.all.clear();
        if !self.pick_dir {
            self.all.push(Entry {
                name: "this folder".into(),
                path: self.dir.clone(),
                is_dir: true,
                is_parent: false,
                is_here: true,
            });
        }
        if let Some(parent) = self.dir.parent() {
            self.all.push(Entry {
                name: "..".into(),
                path: parent.to_path_buf(),
                is_dir: true,
                is_parent: true,
                is_here: false,
            });
        }
        match fs::read_dir(&self.dir) {
            Ok(rd) => {
                let mut entries: Vec<Entry> = rd
                    .filter_map(Result::ok)
                    .map(|e| {
                        let path = e.path();
                        Entry {
                            name: e.file_name().to_string_lossy().into_owned(),
                            // Follow symlinks so linked folders can be opened.
                            is_dir: path.is_dir(),
                            path,
                            is_parent: false,
                            is_here: false,
                        }
                    })
                    .filter(|e| self.show_hidden || !e.name.starts_with('.'))
                    .filter(|e| !self.pick_dir || e.is_dir)
                    .collect();
                entries.sort_by(|a, b| {
                    b.is_dir
                        .cmp(&a.is_dir)
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
                self.all.extend(entries);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        self.apply_filter();
    }

    fn apply_filter(&mut self) {
        let needle = self.filter.to_lowercase();
        let path_like = self.filter_is_path();
        self.visible = self
            .all
            .iter()
            .filter(|e| {
                needle.is_empty()
                    || (path_like && !e.is_here)
                    || (e.is_real() && e.name.to_lowercase().contains(&needle))
            })
            .cloned()
            .collect();
        // Start on the first real entry rather than "this folder" or `..`.
        let first = self.visible.iter().position(Entry::is_real).unwrap_or(0);
        self.state
            .select((!self.visible.is_empty()).then_some(first));
    }

    /// A filter that looks like a path is a "go to" request, not a search.
    fn filter_is_path(&self) -> bool {
        self.filter.contains('/') || self.filter.contains('\\') || self.filter.starts_with('~')
    }

    pub fn selected(&self) -> Option<&Entry> {
        self.state.selected().and_then(|i| self.visible.get(i))
    }

    pub fn select(&mut self, idx: usize) {
        if idx < self.visible.len() {
            self.state.select(Some(idx));
        }
    }

    pub fn move_by(&mut self, delta: isize) {
        if self.visible.is_empty() {
            return;
        }
        let cur = self.state.selected().unwrap_or(0) as isize;
        let next = (cur + delta).clamp(0, self.visible.len() as isize - 1);
        self.state.select(Some(next as usize));
    }

    pub fn is_marked(&self, path: &Path) -> bool {
        self.marked.iter().any(|m| m == path)
    }

    pub fn toggle_mark(&mut self, path: &Path) {
        if let Some(pos) = self.marked.iter().position(|m| m == path) {
            self.marked.remove(pos);
        } else {
            self.marked.push(path.to_path_buf());
        }
    }

    /// Enter a folder (keeps the previous folder selected when going up;
    /// going down starts on its first entry, not on `..`).
    pub fn open_dir(&mut self, dir: PathBuf) {
        let came_from = self.dir.clone();
        self.dir = dir;
        self.filter.clear();
        self.refresh();
        let back = self
            .visible
            .iter()
            .position(|e| e.path == came_from && e.is_real());
        if let Some(i) = back {
            self.state.select(Some(i));
        }
    }

    pub fn go_up(&mut self) {
        if let Some(parent) = self.dir.parent().map(Path::to_path_buf) {
            self.open_dir(parent);
        }
    }

    /// Mark (or unmark) the folder being browsed.
    pub fn toggle_here(&mut self) {
        let dir = self.dir.clone();
        self.toggle_mark(&dir);
    }

    /// Text pasted into the browser goes to the filter (its first line).
    pub fn paste(&mut self, text: &str) {
        let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        self.filter.push_str(line.trim());
        self.error = None;
        self.apply_filter();
    }

    /// Enter on the selected row: open folders, toggle files and "this
    /// folder".
    pub fn activate(&mut self) {
        if self.filter_is_path() {
            self.go_to_typed_path();
            return;
        }
        let Some(entry) = self.selected().cloned() else {
            return;
        };
        if entry.is_here {
            self.toggle_here();
        } else if entry.is_dir {
            self.open_dir(entry.path);
        } else if !self.pick_dir {
            self.toggle_mark(&entry.path);
        }
    }

    /// Resolve the typed path: folders are opened, files are marked.
    fn go_to_typed_path(&mut self) {
        let typed = expand_tilde(self.filter.trim());
        let path = if typed.is_absolute() {
            typed
        } else {
            self.dir.join(typed)
        };
        if path.is_dir() {
            self.open_dir(path);
        } else if path.is_file() && !self.pick_dir {
            if !self.is_marked(&path) {
                self.marked.push(path);
            }
            self.filter.clear();
            self.apply_filter();
        } else {
            self.error = Some(format!("no such file or folder: {}", path.display()));
        }
    }

    /// Short display form of a marked path: relative to the start folder,
    /// or `~`-relative, or absolute. Folders end with a slash; the start
    /// folder itself is "this folder".
    pub fn display(&self, path: &Path) -> String {
        let slash = if path.is_dir() { "/" } else { "" };
        if path == self.base {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            return match name {
                Some(n) => format!("this folder ({n}/)"),
                None => "this folder".to_string(),
            };
        }
        if let Ok(rel) = path.strip_prefix(&self.base) {
            return format!("{}{slash}", rel.display());
        }
        format!("{}{slash}", pretty_path(path))
    }

    fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        self.refresh();
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Outcome {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('r') if ctrl => return Outcome::Run { dry_run: false },
            KeyCode::Char('d') if ctrl => return Outcome::Run { dry_run: true },
            KeyCode::Char('u') if ctrl => self.marked.clear(),
            KeyCode::Esc if !self.filter.is_empty() => {
                self.filter.clear();
                self.apply_filter();
            }
            KeyCode::Esc => return Outcome::Cancel,
            KeyCode::Up => self.move_by(-1),
            KeyCode::Down => self.move_by(1),
            KeyCode::PageUp => self.move_by(-10),
            KeyCode::PageDown => self.move_by(10),
            KeyCode::Home => self.select(0),
            KeyCode::End => self.select(self.visible.len().saturating_sub(1)),
            KeyCode::Enter => self.activate(),
            KeyCode::Right => {
                if let Some(e) = self.selected().filter(|e| e.is_dir && !e.is_here).cloned() {
                    self.open_dir(e.path);
                }
            }
            KeyCode::Left if self.filter.is_empty() => self.go_up(),
            // Hidden files: tab or ctrl+o.
            KeyCode::Tab => self.toggle_hidden(),
            KeyCode::Char('o') if ctrl => self.toggle_hidden(),
            // `.` with nothing typed yet: this folder.
            KeyCode::Char('.') if self.filter.is_empty() && !self.pick_dir => self.toggle_here(),
            KeyCode::Char(' ') if !self.filter_is_path() && !self.pick_dir => {
                if let Some(e) = self.selected().filter(|e| !e.is_parent).cloned() {
                    self.toggle_mark(&e.path);
                    self.move_by(1);
                }
            }
            KeyCode::Backspace if self.filter.is_empty() => self.go_up(),
            KeyCode::Backspace => {
                self.filter.pop();
                self.apply_filter();
            }
            KeyCode::Char(c) if !ctrl => {
                self.filter.push(c);
                self.error = None;
                self.apply_filter();
            }
            _ => {}
        }
        Outcome::Stay
    }
}

/// Absolute path with the home directory shortened to `~`.
pub fn pretty_path(path: &Path) -> String {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    if let Some(home) = home {
        if let Ok(rel) = path.strip_prefix(&home) {
            return Path::new("~").join(rel).display().to_string();
        }
    }
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    /// A private folder per test: tests run in parallel.
    fn fixture(name: &str) -> (PathBuf, FileBrowser) {
        let root = std::env::temp_dir().join(format!("auto-browser-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("decks")).unwrap();
        fs::write(root.join("decks").join("intro.md"), "x").unwrap();
        fs::write(root.join("notes.md"), "x").unwrap();
        fs::write(root.join(".hidden"), "x").unwrap();
        let b = FileBrowser::new(root.clone(), root.clone());
        (root, b)
    }

    #[test]
    fn lists_dirs_first_and_hides_dotfiles() {
        let (_root, b) = fixture("list");
        let names: Vec<&str> = b.visible.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["this folder", "..", "decks", "notes.md"]);
        assert_eq!(
            b.selected().unwrap().name,
            "decks",
            "starts on a real entry"
        );
    }

    /// "this folder" (its row, or `.` before typing) marks the folder
    /// being browsed; `.` after typing is part of the filter.
    #[test]
    fn this_folder_can_be_marked() {
        let (root, mut b) = fixture("here");
        b.on_key(key(KeyCode::Char('.')));
        assert_eq!(b.marked, std::slice::from_ref(&root));
        assert!(b.display(&root).starts_with("this folder ("));
        b.select(0);
        b.on_key(key(KeyCode::Enter));
        assert!(b.marked.is_empty(), "enter on the row unmarks it");
        for c in "notes.md".chars() {
            b.on_key(key(KeyCode::Char(c)));
        }
        assert_eq!(b.filter, "notes.md");
        assert!(b.marked.is_empty());
        assert_eq!(b.visible.len(), 1, "the row hides while filtering");
        b.on_key(key(KeyCode::Esc));
        b.on_key(key(KeyCode::Char('d')));
        b.on_key(key(KeyCode::Enter));
        b.on_key(key(KeyCode::Char('.')));
        assert_eq!(b.marked, [root.join("decks")]);
        assert_eq!(b.display(&root.join("decks")), "decks/");
    }

    #[test]
    fn filter_open_mark_and_go_up() {
        let (root, mut b) = fixture("nav");
        for c in "dec".chars() {
            b.on_key(key(KeyCode::Char(c)));
        }
        assert_eq!(b.selected().unwrap().name, "decks");
        b.on_key(key(KeyCode::Enter));
        assert_eq!(b.dir, root.join("decks"));
        b.on_key(key(KeyCode::Down));
        b.on_key(key(KeyCode::Enter));
        assert!(b.is_marked(&root.join("decks").join("intro.md")));
        assert_eq!(
            b.display(&root.join("decks").join("intro.md")),
            Path::new("decks").join("intro.md").display().to_string()
        );
        b.on_key(key(KeyCode::Backspace));
        assert_eq!(b.dir, root);
        assert_eq!(b.selected().unwrap().name, "decks");
    }

    #[test]
    fn filter_without_matches_is_safe() {
        let (_root, mut b) = fixture("empty");
        for c in "zzz".chars() {
            b.on_key(key(KeyCode::Char(c)));
        }
        assert!(b.visible.is_empty());
        assert!(b.selected().is_none());
        b.on_key(key(KeyCode::Enter));
        b.on_key(key(KeyCode::Down));
    }

    #[test]
    fn typed_path_marks_file() {
        let (root, mut b) = fixture("typed");
        for c in "decks/intro.md".chars() {
            b.on_key(key(KeyCode::Char(c)));
        }
        b.on_key(key(KeyCode::Enter));
        assert!(b.is_marked(&root.join("decks").join("intro.md")));
        assert!(b.filter.is_empty());
    }
}
