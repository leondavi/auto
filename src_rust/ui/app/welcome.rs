//! First steps: where the user's own flows live, and getting a first flow.
//!
//! - macOS / Linux: ask before creating `~/.auto` (with starter flows).
//! - Windows: let the user pick a folder to create, or keep using the
//!   repository / current folder; the choice is remembered.
//! - An empty Flows tab: `n` describes a flow on the Create tab, `i` adds
//!   the starter flows.
//! - `esc` with nothing open steps back out of a view, and never quits.

use super::{App, Input, Mode, Tab, ToastKind, Workspace};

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

    /// Esc with nothing open: step back out of an alternate view (the
    /// composed prompt, the timers list); at the top it only says how to
    /// quit, so pressing esc a few times to leave a dialog never quits.
    pub(super) fn back_out(&mut self) {
        if self.tab == Tab::Flows && self.show_composed {
            self.show_composed = false;
            self.preview_scroll = 0;
        } else if self.tab == Tab::Runs && self.timers.shown {
            self.toggle_timers();
        } else {
            self.toast("press q to quit", ToastKind::Info);
        }
    }

    /// `n` on the Flows tab: describe a new flow on the Create tab.
    pub(super) fn new_flow(&mut self) {
        self.set_tab(Tab::Create);
        if matches!(self.create.phase, crate::ui::create::Phase::Describe) {
            self.create.editing = true;
        }
    }

    /// `i` on an empty Flows tab: write the three starter flows (as
    /// `auto init` does) into this home's folders.
    pub(super) fn add_starter_flows(&mut self) {
        if self.len_of(Tab::Flows) > 0 {
            return;
        }
        match crate::scaffold::write_starters(&self.ws) {
            Ok(written) => {
                self.reload();
                let flows = self.catalog.flows.len();
                if flows == 0 {
                    self.toast(
                        format!(
                            "wrote {} starter files, but no flows load from here: check Settings › Directories",
                            written.len()
                        ),
                        ToastKind::Error,
                    );
                } else {
                    self.toast(
                        format!(
                            "added {flows} starter flows · select one and press enter to run it"
                        ),
                        ToastKind::Success,
                    );
                }
            }
            Err(e) => self.toast(
                format!("could not add the starter flows: {e:#}"),
                ToastKind::Error,
            ),
        }
    }
}
