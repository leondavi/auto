//! Choosing where the Create tab saves a flow: the folder picker behind
//! Browse…, and, after saving somewhere auto doesn't search from this
//! home, the offer to add that folder to auto's folders.
//!
//! Nothing changes behind the user's back: the config is only written
//! after a yes, and then only with the new folders. Other settings that
//! are changed but not saved stay that way (still "unsaved").

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::{App, Mode, ToastKind};
use crate::authoring::Place;
use crate::config::{DirKind, Workspace};
use crate::ui::browser::{FileBrowser, Outcome};

impl App {
    /// Browse…: pick any folder to save into.
    pub(super) fn open_save_folder(&mut self) {
        let start = self.create.save.browse_start(&self.ws);
        let picker = FileBrowser::folder_picker(start, self.start_dir.clone());
        self.mode = Mode::SaveFolder(Box::new(picker));
    }

    pub(super) fn on_save_folder_key(
        &mut self,
        mut picker: Box<FileBrowser>,
        key: KeyEvent,
    ) -> Mode {
        match picker.on_key(key) {
            Outcome::Stay => Mode::SaveFolder(picker),
            Outcome::Cancel => Mode::Normal,
            Outcome::Run { .. } => {
                self.create.use_folder(&self.ws, &picker.dir);
                Mode::Normal
            }
        }
    }

    /// A click on one of the Save to places.
    pub fn choose_place(&mut self, idx: usize) {
        self.create.choose(&self.ws, idx);
    }

    /// The flow `name` was just saved: show it, and when auto won't find
    /// it from this home, ask whether to add its folders.
    pub(super) fn after_flow_saved(&mut self, name: String) {
        self.reload();
        self.select_flow(&name);
        match self.create.saved_place().cloned() {
            Some(place) if !place.searched(&self.ws) => {
                self.mode = Mode::AddFolders(Box::new(place), name);
            }
            _ => self.toast(format!("flow {name} saved"), ToastKind::Success),
        }
    }

    /// The answer to "Add <folder> to auto's folders?".
    pub(super) fn on_add_folders_key(&mut self, place: &Place, name: &str, key: KeyEvent) {
        if matches!(key.code, KeyCode::Char('y') | KeyCode::Char('Y')) {
            self.add_place_folders(place, name);
        } else {
            self.toast(
                format!("flow {name} saved · not added to auto's folders"),
                ToastKind::Success,
            );
        }
    }

    /// Add the place's folders to this home's config file, and to the
    /// settings shown here (as saved). Only that change is written: the
    /// file is read fresh, so unsaved settings are not saved with it.
    fn add_place_folders(&mut self, place: &Place, name: &str) {
        // Folders the flow didn't need yet (often skills/) are made too, so
        // Settings doesn't list them as missing.
        let made = DirKind::ALL
            .into_iter()
            .try_for_each(|k| std::fs::create_dir_all(place.dir(k)));
        let written = made
            .map_err(anyhow::Error::from)
            .and_then(|()| Workspace::load(Some(&self.ws.home)))
            .and_then(|mut disk| {
                place.add_to(&mut disk);
                disk.save()
            });
        if let Err(e) = written {
            self.toast(format!("folders not added: {e:#}"), ToastKind::Error);
            return;
        }
        place.add_to(&mut self.ws);
        let mut saved = Workspace {
            home: self.ws.home.clone(),
            config: self.saved.clone(),
        };
        place.add_to(&mut saved);
        self.saved = saved.config;
        self.reload();
        self.select_flow(name);
        self.toast(
            format!("folders added · flow {name} is listed"),
            ToastKind::Success,
        );
    }
}
