//! First launch: where the user's own flows live.
//!
//! - macOS / Linux: ask before creating `~/.auto` (with starter flows).
//! - Windows: let the user pick a folder to create, or keep using the
//!   repository / current folder; the choice is remembered.

use super::{App, Input, Mode, ToastKind, Workspace};

impl App {
    /// On a real launch (not in tests): ask where the user's flows live if
    /// that hasn't been settled. Never creates anything by itself.
    pub fn welcome_if_needed(&mut self) {
        if !crate::scaffold::needs_user_home(&self.ws) {
            return;
        }
        self.mode = if cfg!(windows) {
            let suggested = crate::config::default_user_home().unwrap_or_default();
            Mode::ChooseHome(Input::new(&suggested.display().to_string()))
        } else {
            Mode::ConfirmCreateHome
        };
    }

    /// Windows: create the personal folder the user typed and remember it.
    /// Stays in the dialog when the path is empty or can't be created.
    pub(super) fn choose_home_folder(&mut self, typed: &str) -> Mode {
        use crate::config::{self, HomeChoice};
        let typed = typed.trim();
        if typed.is_empty() {
            self.toast(
                "type a folder, or press esc to keep using this one",
                ToastKind::Error,
            );
            return Mode::ChooseHome(Input::new(""));
        }
        let cwd = std::env::current_dir().unwrap_or_default();
        let dir = cwd.join(config::expand_tilde(typed));
        // Never scatter starter files into a folder that holds other things
        // (say, Documents): a new, empty or existing auto folder only.
        let occupied = !dir.join(config::CONFIG_FILE).is_file()
            && std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some());
        if occupied {
            self.toast(
                "that folder already has files — pick a new or empty folder, or an existing auto folder",
                ToastKind::Error,
            );
            return Mode::ChooseHome(Input::new(typed));
        }
        let created = if dir.join(config::CONFIG_FILE).is_file() {
            Workspace::load(Some(&dir)) // an existing auto folder: just use it
        } else {
            crate::scaffold::create_home_at(&dir)
        };
        let result = created.and_then(|home| {
            config::save_home_choice(&HomeChoice::Folder(dir.clone()))?;
            Ok(home)
        });
        match result {
            Ok(home) => {
                // Outside a repo, the new folder becomes the home; inside
                // one, it is layered under the repo's own folders.
                if !self.ws.home.join(config::CONFIG_FILE).is_file() {
                    self.ws = home;
                }
                self.saved = self.ws.config.clone();
                self.reload();
                self.toast(
                    format!("using {} for your flows", dir.display()),
                    ToastKind::Success,
                );
                Mode::Normal
            }
            Err(e) => {
                self.toast(
                    format!("could not create the folder: {e:#}"),
                    ToastKind::Error,
                );
                Mode::ChooseHome(Input::new(typed))
            }
        }
    }

    /// Windows: no personal folder; keep using the repo (current) folder.
    pub(super) fn keep_repo_home(&mut self) {
        match crate::config::save_home_choice(&crate::config::HomeChoice::Repo) {
            Ok(()) => {
                let home = self.ws.home.display().to_string();
                self.toast(
                    format!("keeping {home} — set AUTO_HOME or use --home to change"),
                    ToastKind::Info,
                );
            }
            Err(e) => self.toast(format!("choice not saved: {e:#}"), ToastKind::Error),
        }
    }

    /// Create `~/.auto` with the starter flows (after the user agreed).
    pub(super) fn create_home(&mut self) {
        match crate::scaffold::create_user_home(&mut self.ws) {
            Ok(()) => {
                self.saved = self.ws.config.clone();
                self.reload();
                let home = self.ws.home.display().to_string();
                self.toast(
                    format!("created {home} with three starter flows"),
                    ToastKind::Success,
                );
            }
            Err(e) => self.toast(
                format!("could not create the folder: {e:#}"),
                ToastKind::Error,
            ),
        }
    }
}
