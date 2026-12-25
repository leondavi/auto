//! UI state and keyboard handling. Rendering lives in `render.rs`,
//! `panes.rs` and `dialogs.rs`; mouse events are translated in `mouse.rs`.
//! This file only decides *what* the UI shows and how input changes it.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::ListState;

use super::create::{self, CreateState};
use super::dirs::{DirEditor, DirsOutcome};
use super::mouse::Hits;
use super::preflight::Refusal;
pub use super::text::Input;
use super::Launch;
use crate::catalog::{Catalog, LoadIssue};
use crate::config::{Config, Workspace};

mod chaining;
mod confirm;
mod dash;
mod modes;
mod resume;
mod run;
mod runs;
mod save_place;
mod timers;
mod welcome;
use crate::scan::{self, Detection};
use crate::settings::{self, Kind, Setting};
pub use modes::{Mode, Tab};
pub use resume::{ago, ResumeOffer, RunHistory, RunSummary};
pub use run::{run_vars, RunChoices};
pub use runs::{LiveNote, RunFacts, MAX_RUNS};

/// How long a toast stays visible; an error stays longer, to be read.
const TOAST_TTL: Duration = Duration::from_secs(4);
const ERROR_TTL: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

/// UI state that survives stepping out to run a flow and coming back.
pub struct Carry {
    saved: Config,
    create: CreateState,
    run_choices: RunChoices,
    browser_dir: Option<PathBuf>,
    tab: Tab,
    flow: Option<String>,
    /// The run being launched, to look for in history afterwards.
    launched: Option<resume::Launched>,
}

/// The whole UI state.
pub struct App {
    pub ws: Workspace,
    /// Config as last saved, used to detect unsaved changes.
    pub saved: Config,
    pub catalog: Catalog,
    pub tab: Tab,
    /// List selection per tab (indexed by `Tab::index`).
    pub lists: [ListState; 7],
    pub settings: Vec<Setting>,
    /// Vertical scroll of the right-hand preview pane.
    pub preview_scroll: u16,
    /// Vertical scroll of the key reference (`?`).
    pub help_scroll: u16,
    /// Flows tab: show the fully composed prompt instead of the summary.
    pub show_composed: bool,
    /// The composed prompt as last shown (composing is slow; see
    /// `panes/flows.rs`).
    pub composed: Option<super::panes::ComposedCache>,
    pub mode: Mode,
    pub toast: Option<(String, ToastKind, Instant)>,
    pub scan: Option<Vec<Detection>>,
    scan_rx: Option<Receiver<Vec<Detection>>>,
    pub scan_started: Instant,
    /// A file the event loop should open in `$EDITOR`.
    pub pending_edit: Option<PathBuf>,
    pub launch: Option<Launch>,
    pub quit: bool,
    /// Clickable regions from the last frame.
    pub hits: Hits,
    /// The Create tab (describe → agent drafts → approve).
    pub create: CreateState,
    /// Folder the UI was started in; the file browser starts here.
    pub start_dir: PathBuf,
    /// The Run wizard's choices (targets, variables, agent…).
    pub run_choices: RunChoices,
    /// The last check before a run: what it was for, and its answer.
    run_check: Option<(String, Result<Vec<String>, Refusal>)>,
    /// Last folder the file browser showed, reused on the next run.
    browser_dir: Option<PathBuf>,
    /// This home's background dashboard, as last seen (refreshed on tick).
    pub bg_dashboard: Option<crate::dashboard::background::Info>,
    dashboard_checked: Instant,
    /// Selected button of the open confirm dialog (and which dialog).
    focus: (Option<std::mem::Discriminant<Mode>>, usize),
    /// Recorded runs, read in the background (see `app/resume.rs`).
    pub history: RunHistory,
    /// The Runs tab lists only runs started in `start_dir` (`h`).
    pub runs_here: bool,
    /// The Runs tab's timers list (`t`).
    pub timers: timers::TimerPane,
    /// A note written for a run and backed out of (esc, a click outside
    /// the box): (run id, text), offered again when a note box opens for
    /// that run, so a stray key doesn't lose it.
    pub(super) note_draft: Option<(String, String)>,
    /// The run just launched (carried across it)…
    launched: Option<resume::Launched>,
    /// …and, back in the UI, the one to look for once history is read.
    after_run: Option<resume::Launched>,
}

impl App {
    pub fn new(ws: Workspace) -> App {
        let catalog = Catalog::load(&ws);
        let settings = settings::all(&ws.config);
        let ws_default_brand = ws.config.default_brand.clone();
        let start_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut app = App {
            saved: ws.config.clone(),
            ws,
            catalog,
            tab: Tab::Flows,
            lists: Default::default(),
            settings,
            preview_scroll: 0,
            help_scroll: 0,
            show_composed: false,
            composed: None,
            mode: Mode::Normal,
            toast: None,
            scan: None,
            scan_rx: None,
            scan_started: Instant::now(),
            pending_edit: None,
            launch: None,
            quit: false,
            hits: Hits::default(),
            create: CreateState::new(ws_default_brand, start_dir.clone()),
            run_choices: RunChoices::default(),
            run_check: None,
            start_dir,
            browser_dir: None,
            bg_dashboard: None,
            dashboard_checked: Instant::now(),
            focus: (None, 0),
            history: RunHistory::default(),
            runs_here: false,
            timers: timers::TimerPane::default(),
            note_draft: None,
            launched: None,
            after_run: None,
        };
        app.create.recheck(&app.ws);
        app.refresh_dashboard();
        app.start_history_load();
        for list in &mut app.lists {
            list.select(Some(0));
        }
        app.start_scan();
        app
    }

    // ----- derived state ---------------------------------------------------

    pub fn dirty(&self) -> bool {
        self.ws.config != self.saved
    }

    pub fn scanning(&self) -> bool {
        self.scan_rx.is_some()
    }

    pub fn selected(&self) -> usize {
        self.lists[self.tab.index()].selected().unwrap_or(0)
    }

    /// The active tab's list has a row to act on.
    pub fn has_selection(&self) -> bool {
        self.len() > 0
    }

    pub fn list_state(&mut self) -> &mut ListState {
        &mut self.lists[self.tab.index()]
    }

    fn len(&self) -> usize {
        self.len_of(self.tab)
    }

    /// Rows in a tab's list (the Flows tab also lists broken flow files).
    fn len_of(&self, tab: Tab) -> usize {
        match tab {
            Tab::Flows => self.catalog.flows.len() + self.broken_flows().len(),
            Tab::Runs if self.timers.shown => self.timers.list.len(),
            Tab::Runs => self.listed_runs().count(),
            Tab::Create => 0,
            Tab::Prompts => self.catalog.prompts.len(),
            Tab::Skills => self.catalog.skills.len(),
            Tab::Brands => self.scan.as_ref().map_or(0, Vec::len),
            Tab::Settings => self.settings.len(),
        }
    }

    pub fn current_setting(&self) -> Option<&Setting> {
        (self.tab == Tab::Settings)
            .then(|| self.settings.get(self.selected()))
            .flatten()
    }

    // ----- background work -------------------------------------------------

    /// Start (or restart) the brand scan on a background thread.
    pub fn start_scan(&mut self) {
        let (tx, rx) = mpsc::channel();
        let config = self.ws.config.clone();
        thread::spawn(move || {
            // Tests never start the installed agent programs.
            let found = if cfg!(test) {
                Vec::new()
            } else {
                scan::scan(&config)
            };
            let _ = tx.send(found);
        });
        self.scan_rx = Some(rx);
        self.scan_started = Instant::now();
    }

    /// Called every frame: collect finished background work, expire toasts.
    pub fn tick(&mut self) {
        self.create.poll(&self.ws);
        self.poll_history();
        if self.tab == Tab::Runs && matches!(self.mode, Mode::Normal) {
            if self.timers.shown {
                self.refresh_timers_if_due();
            } else {
                self.refresh_runs_if_due(false);
            }
        }
        if self.dashboard_checked.elapsed() >= Duration::from_secs(2) {
            self.refresh_dashboard();
        }
        if let Some(rx) = &self.scan_rx {
            if let Ok(result) = rx.try_recv() {
                let found = result.iter().filter(|d| d.found()).count();
                self.scan = Some(result);
                self.scan_rx = None;
                self.clamp_selection();
                if self.tab == Tab::Brands {
                    let msg = match found {
                        0 => "no agent CLIs found: install one, or add yours under custom_brands"
                            .to_string(),
                        1 => "found 1 agent CLI".to_string(),
                        n => format!("found {n} agent CLIs"),
                    };
                    self.toast(msg, ToastKind::Info);
                }
            }
        }
        if self.toast.as_ref().is_some_and(|(_, kind, at)| {
            at.elapsed()
                > if *kind == ToastKind::Error {
                    ERROR_TTL
                } else {
                    TOAST_TTL
                }
        }) {
            self.toast = None;
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>, kind: ToastKind) {
        self.toast = Some((msg.into(), kind, Instant::now()));
    }

    /// Re-read `auto.config.json` after it was edited by hand. Settings
    /// changed here and not saved yet are kept on top of the file (they
    /// stay unsaved); where the file changed the same setting, the file
    /// wins, since it was edited last.
    pub fn reload_config(&mut self) {
        match Workspace::load(Some(&self.ws.home)) {
            Ok(mut ws) => {
                let unsaved = self.dirty();
                let disk = ws.config.clone();
                if unsaved {
                    // What the file changed, over what was changed here.
                    let mine = crate::config::merge_changes(&self.ws.config, &self.saved, &disk);
                    ws.config = mine;
                }
                self.ws = ws;
                self.saved = disk;
                self.reload();
                self.start_scan();
                if self.dirty() {
                    self.toast(
                        "config reloaded · your unsaved changes here are kept: press s to save them",
                        ToastKind::Info,
                    );
                }
            }
            Err(e) => self.toast(format!("config not reloaded: {e:#}"), ToastKind::Error),
        }
    }

    /// Reload catalog and setting list after a config or file change.
    pub fn reload(&mut self) {
        self.run_check = None;
        self.composed = None;
        self.catalog = Catalog::load(&self.ws);
        self.settings = settings::all(&self.ws.config);
        self.create.recheck(&self.ws);
        self.clamp_selection();
    }

    fn clamp_selection(&mut self) {
        for tab in Tab::ALL {
            let len = self.len_of(tab);
            let list = &mut self.lists[tab.index()];
            let sel = list.selected().unwrap_or(0);
            list.select(Some(sel.min(len.saturating_sub(1))));
        }
    }

    // ----- key handling ----------------------------------------------------

    pub fn on_key(&mut self, key: KeyEvent) {
        self.handle_key(key);
        // A dialog that closed forgets its selection, so the next one of
        // the same kind opens on its (safe) default button again.
        if self.confirm().is_none() {
            self.focus = (None, 0);
        }
    }

    /// Pasted text (bracketed paste): inserted into the text box that has
    /// the keyboard, never taken as keys (a newline would confirm it).
    pub fn on_paste(&mut self, text: &str) {
        match &mut self.mode {
            Mode::ResumeNote(_, note) => note.insert(text),
            Mode::LiveNote(live) => live.editor.insert(text),
            Mode::EditSetting(input) | Mode::ChooseHome(input) => input.insert(text),
            Mode::RunWizard(wizard) => wizard.paste(text),
            Mode::SaveFolder(picker) => picker.paste(text),
            Mode::ChainBuilder(builder) => builder.paste(text),
            Mode::EditDirs(editor) => {
                if let Some(picker) = editor.picker.as_mut() {
                    picker.paste(text);
                }
            }
            Mode::Normal if self.tab == Tab::Create => self.create.paste(text),
            _ => {}
        }
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.quit = true;
            return;
        }
        // Confirm dialogs: arrows move the selection; only a button's key
        // (or enter on the selected one) reaches the handlers below.
        let key = if self.confirm().is_some() {
            match self.confirm_key(key) {
                Some(k) => k,
                None => return,
            }
        } else {
            key
        };

        let mode = std::mem::replace(&mut self.mode, Mode::Normal);
        self.mode = match mode {
            Mode::Normal => {
                self.on_normal_key(key);
                return;
            }
            Mode::EditSetting(input) => self.on_edit_key(input, key),
            Mode::RunWizard(wizard) => self.on_wizard_key(wizard, key),
            Mode::EditDirs(editor) => self.on_dirs_key(editor, key),
            Mode::ResumeRun(offer) => self.on_resume_key(offer, key),
            Mode::ResumeNote(offer, input) => self.on_resume_note_key(offer, input, key),
            Mode::LiveNote(note) => self.on_live_note_key(note, key),
            Mode::ConfirmHardNote(note, cost) => self.on_hard_note_key(note, cost, key),
            Mode::ConfirmStopTimer(t) => {
                self.on_stop_timer_key(&t, key);
                Mode::Normal
            }
            Mode::ConfirmFlushTimers { here, all } => {
                self.on_flush_timers_key(&here, &all, key);
                Mode::Normal
            }
            Mode::ChainBuilder(b) => self.on_chain_key(b, key),
            Mode::SaveFolder(picker) => self.on_save_folder_key(picker, key),
            Mode::AddFolders(place, name) => {
                self.on_add_folders_key(&place, &name, key);
                Mode::Normal
            }
            Mode::DashboardStart => {
                match key.code {
                    KeyCode::Char('b') => self.start_dashboard(true),
                    KeyCode::Enter | KeyCode::Char('u') => self.start_dashboard(false),
                    _ => {}
                }
                Mode::Normal
            }
            Mode::DashboardRunning(info) => {
                match key.code {
                    KeyCode::Enter | KeyCode::Char('o') => self.show_dashboard(&info.url),
                    KeyCode::Char('s') => self.stop_dashboard(),
                    _ => {}
                }
                Mode::Normal
            }
            Mode::ConfirmExport(flow) => {
                match key.code {
                    KeyCode::Char('p') => self.export_flow(&flow, false),
                    KeyCode::Char('u') => self.export_flow(&flow, true),
                    _ => {}
                }
                Mode::Normal
            }
            Mode::ConfirmTeach => {
                match key.code {
                    KeyCode::Char('p') => self.teach(false),
                    KeyCode::Char('u') => self.teach(true),
                    _ => {}
                }
                Mode::Normal
            }
            Mode::ConfirmCreateHome => {
                if matches!(
                    key.code,
                    KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter
                ) {
                    self.create_home();
                } else {
                    self.toast(
                        "not created — run `auto init` or reopen auto ui when you want it",
                        ToastKind::Info,
                    );
                }
                Mode::Normal
            }
            Mode::ChooseHome(mut input) => match key.code {
                KeyCode::Enter => self.choose_home_folder(&input.value),
                KeyCode::Esc => {
                    self.keep_repo_home();
                    Mode::Normal
                }
                _ => {
                    input.edit(key);
                    Mode::ChooseHome(input)
                }
            },
            Mode::ConfirmReset => {
                if matches!(key.code, KeyCode::Char('y') | KeyCode::Char('Y')) {
                    self.reset_defaults();
                }
                Mode::Normal
            }
            Mode::ConfirmDiscardDraft => {
                if matches!(key.code, KeyCode::Char('y') | KeyCode::Char('Y')) {
                    self.create.discard();
                    self.toast(
                        "draft discarded · your description is kept: d drafts it again",
                        ToastKind::Info,
                    );
                }
                Mode::Normal
            }
            Mode::ConfirmQuit => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    self.quit = true;
                    Mode::Normal
                }
                KeyCode::Char('s') if self.dirty() => {
                    self.save();
                    // Settings saved; an unsaved Create flow still needs a say.
                    self.quit = !self.dirty() && !self.create.has_unsaved_proposal();
                    if self.create.has_unsaved_proposal() {
                        self.tab = Tab::Create;
                        self.toast(
                            "settings saved — your flow on the Create tab is still unsaved",
                            ToastKind::Info,
                        );
                    }
                    Mode::Normal
                }
                _ => Mode::Normal,
            },
            // ↑↓ scroll the key reference; any other key closes it.
            Mode::Help => match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    self.help_scroll = self.help_scroll.saturating_sub(1);
                    Mode::Help
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.help_scroll = self.help_scroll.saturating_add(1);
                    Mode::Help
                }
                KeyCode::PageUp => {
                    self.help_scroll = self.help_scroll.saturating_sub(10);
                    Mode::Help
                }
                KeyCode::PageDown => {
                    self.help_scroll = self.help_scroll.saturating_add(10);
                    Mode::Help
                }
                _ => Mode::Normal,
            },
        };
    }

    fn on_normal_key(&mut self, key: KeyEvent) {
        if self.tab == Tab::Create && self.on_create_key(key) {
            return;
        }
        if self.tab == Tab::Runs && self.on_runs_key(key) {
            return;
        }
        match key.code {
            KeyCode::Char('q') => self.request_quit(),
            KeyCode::Esc => self.back_out(),
            KeyCode::Char('?') => {
                self.help_scroll = 0;
                self.mode = Mode::Help;
            }
            KeyCode::Char('w') => self.open_dashboard(),
            KeyCode::Tab => self.switch_tab(1),
            KeyCode::BackTab => self.switch_tab(Tab::ALL.len() - 1),
            KeyCode::Char(c @ '1'..='7') => self.set_tab(Tab::ALL[c as usize - '1' as usize]),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::PageDown => self.preview_scroll = self.preview_scroll.saturating_add(10),
            KeyCode::PageUp => self.preview_scroll = self.preview_scroll.saturating_sub(10),
            KeyCode::Char('s') => self.save(),
            // On the Flows tab, R continues the selected flow's last run.
            KeyCode::Char('R') if self.tab == Tab::Flows => self.offer_selected_run(),
            // Resetting every setting is offered only where they are.
            KeyCode::Char('R') if self.tab == Tab::Settings => self.mode = Mode::ConfirmReset,
            KeyCode::Char('e') => self.edit_selected_file(),
            _ => self.on_tab_key(key),
        }
    }

    /// Keys whose meaning depends on the active tab.
    fn on_tab_key(&mut self, key: KeyEvent) {
        match (self.tab, key.code) {
            (Tab::Flows, KeyCode::Enter) => self.open_run_wizard(),
            (Tab::Flows, KeyCode::Char('c')) => self.open_chain_builder(),
            (Tab::Flows, KeyCode::Char('n')) => self.new_flow(),
            (Tab::Flows, KeyCode::Char('i')) => self.add_starter_flows(),
            (Tab::Flows, KeyCode::Char('x')) => {
                if let Some(flow) = self.catalog.flows.get(self.selected()) {
                    if flow.is_chain() {
                        // Agents can't run chains natively; say so now
                        // rather than after a confirmation.
                        self.toast(
                            format!(
                                "{} is a chain: agents can't run it natively — run it here (enter)",
                                flow.name
                            ),
                            ToastKind::Info,
                        );
                    } else {
                        self.mode = Mode::ConfirmExport(flow.name.clone());
                    }
                } else if self.selected_broken_flow().is_some() {
                    self.toast_broken_flow();
                }
            }
            (Tab::Flows, KeyCode::Char('p')) => {
                self.show_composed = !self.show_composed;
                // Composed afresh each time it opens (files may have changed).
                self.composed = None;
                self.preview_scroll = 0;
            }
            (Tab::Brands, KeyCode::Char('r')) if !self.scanning() => self.start_scan(),
            (Tab::Brands, KeyCode::Char('t')) => self.mode = Mode::ConfirmTeach,
            (Tab::Brands, KeyCode::Enter) => self.make_selected_brand_default(),
            (Tab::Settings, KeyCode::Enter) => self.begin_setting_edit(),
            // ←/→ always switch tabs (handled below), as on every other tab;
            // choices cycle with space (and enter / click via begin_setting_edit).
            (Tab::Settings, KeyCode::Char(' ')) => self.cycle_setting(1),
            (Tab::Settings, KeyCode::Backspace | KeyCode::Delete | KeyCode::Char('d')) => {
                self.unset_setting()
            }
            (_, KeyCode::Left) => self.switch_tab(Tab::ALL.len() - 1),
            (_, KeyCode::Right) => self.switch_tab(1),
            _ => {}
        }
    }

    fn on_edit_key(&mut self, mut input: Input, key: KeyEvent) -> Mode {
        match key.code {
            KeyCode::Esc => Mode::Normal,
            KeyCode::Enter => {
                if let Some(setting) = self.current_setting().cloned() {
                    self.apply_setting(&setting.key, &input.value);
                }
                Mode::Normal
            }
            _ => {
                input.edit(key);
                Mode::EditSetting(input)
            }
        }
    }

    fn on_dirs_key(&mut self, mut editor: Box<DirEditor>, key: KeyEvent) -> Mode {
        let ws = self.ws.clone();
        match editor.on_key(key, |p| ws.storable(p)) {
            DirsOutcome::Stay => Mode::EditDirs(editor),
            DirsOutcome::Cancel => Mode::Normal,
            DirsOutcome::Save(dirs) => {
                *self.ws.config.dirs_mut(editor.kind) = dirs;
                self.reload();
                self.toast(
                    format!("{} folders updated · press s to save", editor.kind.title()),
                    ToastKind::Success,
                );
                Mode::Normal
            }
        }
    }

    /// Keys on the Create tab. Returns true when consumed. While a text
    /// field has focus only tab / shift+tab escape to the other tabs.
    fn on_create_key(&mut self, key: KeyEvent) -> bool {
        let typing = self.create.typing();
        if typing && matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
            // Tab leaves the text box (keeping the text) and the tab.
            self.create.editing = false;
            return false;
        }
        let ws = self.ws.clone();
        match self.create.on_key(&ws, key) {
            create::Outcome::Handled => true,
            create::Outcome::Ignored => {
                typing && !(key.code == KeyCode::Esc && self.create.input.value.is_empty())
            }
            create::Outcome::Saved(name) => {
                self.after_flow_saved(name);
                true
            }
            create::Outcome::Browse => {
                self.open_save_folder();
                true
            }
            create::Outcome::ConfirmDiscard => {
                self.mode = Mode::ConfirmDiscardDraft;
                true
            }
            create::Outcome::OpenFlow(name) => {
                self.set_tab(Tab::Flows);
                if let Some(i) = self.catalog.flows.iter().position(|f| f.name == name) {
                    self.select(i);
                }
                true
            }
        }
    }

    // ----- actions ---------------------------------------------------------

    fn request_quit(&mut self) {
        if self.dirty() || self.create.has_unsaved_proposal() {
            self.mode = Mode::ConfirmQuit;
        } else {
            self.quit = true;
        }
    }

    pub(super) fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.preview_scroll = 0;
        match tab {
            Tab::Flows => self.refresh_history_if_stale(),
            Tab::Runs => self.refresh_runs_if_due(true),
            _ => {}
        }
    }

    fn switch_tab(&mut self, step: usize) {
        let next = (self.tab.index() + step) % Tab::ALL.len();
        self.set_tab(Tab::ALL[next]);
    }

    /// Select row `idx` of the active tab's list.
    pub(super) fn select(&mut self, idx: usize) {
        if idx < self.len() {
            self.list_state().select(Some(idx));
            self.preview_scroll = 0;
        }
    }

    pub(super) fn move_selection(&mut self, delta: isize) {
        let len = self.len();
        if len == 0 {
            return;
        }
        let cur = self.selected() as isize;
        let next = (cur + delta).rem_euclid(len as isize) as usize;
        self.list_state().select(Some(next));
        self.preview_scroll = 0;
    }

    fn save(&mut self) {
        // Keep what was changed elsewhere since this window loaded the
        // settings (`auto config set`, another window): only the changes
        // made here are written over the file as it is now.
        if let Ok(disk) = Workspace::load(Some(&self.ws.home)) {
            self.ws.config =
                crate::config::merge_changes(&disk.config, &self.saved, &self.ws.config);
        }
        match self.ws.save() {
            Ok(()) => {
                self.saved = self.ws.config.clone();
                let path = self.ws.config_path();
                self.toast(format!("saved {}", path.display()), ToastKind::Success);
            }
            Err(e) => self.toast(format!("save failed: {e:#}"), ToastKind::Error),
        }
    }

    fn reset_defaults(&mut self) {
        match self.ws.reset() {
            Ok(()) => {
                self.saved = self.ws.config.clone();
                self.reload();
                self.start_scan();
                self.toast("all settings restored to defaults", ToastKind::Success);
            }
            Err(e) => self.toast(format!("reset failed: {e:#}"), ToastKind::Error),
        }
    }

    fn begin_setting_edit(&mut self) {
        let Some(setting) = self.current_setting().cloned() else {
            return;
        };
        match setting.kind {
            Kind::Choice(_) => {
                self.cycle_setting(1);
                return;
            }
            Kind::Dirs(kind) => {
                let dirs = self.ws.config.dirs(kind).clone();
                self.mode =
                    Mode::EditDirs(Box::new(DirEditor::new(kind, dirs, self.ws.home.clone())));
                return;
            }
            Kind::Text | Kind::Args => {}
        }
        let current = settings::get(&self.ws.config, &setting.key).unwrap_or_default();
        self.mode = Mode::EditSetting(Input::new(&current));
    }

    fn cycle_setting(&mut self, delta: isize) {
        let Some(setting) = self.current_setting().cloned() else {
            return;
        };
        let Kind::Choice(choices) = &setting.kind else {
            return;
        };
        if choices.is_empty() {
            return;
        }
        let current = settings::get(&self.ws.config, &setting.key).unwrap_or_default();
        let idx = choices.iter().position(|c| *c == current).unwrap_or(0) as isize;
        let next = &choices[(idx + delta).rem_euclid(choices.len() as isize) as usize];
        self.apply_setting(&setting.key, next);
    }

    fn unset_setting(&mut self) {
        let Some(key) = self.current_setting().map(|s| s.key.clone()) else {
            return;
        };
        let label = self
            .current_setting()
            .map_or_else(|| key.clone(), |s| s.label.clone());
        match settings::unset(&mut self.ws.config, &key) {
            Ok(()) => {
                self.after_setting_change(&key);
                self.toast(
                    format!("{label} is back to its default · press s to save"),
                    ToastKind::Info,
                );
            }
            Err(e) => self.toast(format!("{e:#}"), ToastKind::Error),
        }
    }

    fn apply_setting(&mut self, key: &str, value: &str) {
        match settings::set(&mut self.ws.config, key, value) {
            Ok(()) => self.after_setting_change(key),
            Err(e) => self.toast(format!("{e:#}"), ToastKind::Error),
        }
    }

    fn after_setting_change(&mut self, key: &str) {
        if key.ends_with("_dirs") {
            self.reload();
        }
        if key.ends_with(".binary") {
            self.start_scan();
        }
    }

    fn make_selected_brand_default(&mut self) {
        let Some(det) = self
            .scan
            .as_ref()
            .and_then(|s| s.get(self.selected()))
            .cloned()
        else {
            return;
        };
        self.ws.config.default_brand = det.id.clone();
        if det.found() {
            self.toast(
                format!("{} is now your default agent · press s to save", det.name),
                ToastKind::Success,
            );
        } else {
            self.toast(
                format!(
                    "{} is now the default, but it isn't installed here · press s to save",
                    det.name
                ),
                ToastKind::Error,
            );
        }
    }

    fn edit_selected_file(&mut self) {
        let idx = self.selected();
        self.pending_edit = match self.tab {
            Tab::Flows => self
                .catalog
                .flows
                .get(idx)
                .map(|f| f.source.clone())
                .or_else(|| self.selected_broken_flow().map(|i| i.path.clone())),
            Tab::Prompts => self.catalog.prompts.get(idx).map(|p| p.path.clone()),
            Tab::Skills => self.catalog.skills.get(idx).map(|s| s.path.clone()),
            Tab::Brands | Tab::Settings => Some(self.ws.config_path()),
            Tab::Create | Tab::Runs => None,
        };
    }

    /// Export one flow (from the confirmation dialog).
    fn export_flow(&mut self, flow: &str, user: bool) {
        let opts = crate::export::ExportOptions {
            brands: vec![],
            user,
            out: self.start_dir.clone(),
            force: false,
            dry_run: false,
            link: false,
            check: false,
        };
        match crate::export::export(&self.ws, &[flow.to_string()], &opts) {
            Ok(written) => {
                let created = written
                    .iter()
                    .filter(|w| w.status == "created" || w.status == "overwritten")
                    .count();
                let skipped = written
                    .iter()
                    .filter(|w| w.status.starts_with("skipped"))
                    .count();
                let agents: std::collections::BTreeSet<&str> =
                    written.iter().map(|w| w.brand.as_str()).collect();
                let mut msg = format!(
                    "exported {flow} for {} agents: {created} files written",
                    agents.len()
                );
                if skipped > 0 {
                    msg.push_str(&format!(", {skipped} already existed"));
                }
                self.toast(msg, ToastKind::Success);
            }
            Err(e) => self.toast(format!("export failed: {e:#}"), ToastKind::Error),
        }
    }

    /// Teach the agents to write flows (`auto teach`): user-wide, or into
    /// the folder the UI was opened in.
    fn teach(&mut self, user: bool) {
        let opts = crate::export::ExportOptions {
            brands: vec![],
            user,
            out: self.start_dir.clone(),
            force: false,
            dry_run: false,
            link: false,
            check: false,
        };
        match crate::actions::install_teach_skill(&self.ws, &opts) {
            Ok(written) => {
                let new = written
                    .iter()
                    .filter(|w| w.status == "created" || w.status == "overwritten")
                    .count();
                let msg = match (new, written.len()) {
                    (0, _) => "your agents already have the auto-flows skill".to_string(),
                    (n, _) => format!(
                        "taught {n} agent{}: ask one to \"make an auto flow that …\"",
                        if n == 1 { "" } else { "s" }
                    ),
                };
                self.toast(msg, ToastKind::Success);
            }
            Err(e) => self.toast(format!("teach failed: {e:#}"), ToastKind::Error),
        }
    }

    /// Take the state worth keeping across a run (see [`Carry`]).
    pub fn carry(&mut self) -> Carry {
        let flow = self
            .catalog
            .flows
            .get(self.lists[Tab::Flows.index()].selected().unwrap_or(0))
            .map(|f| f.name.clone());
        Carry {
            saved: self.saved.clone(),
            create: std::mem::replace(
                &mut self.create,
                CreateState::new(self.ws.config.default_brand.clone(), self.start_dir.clone()),
            ),
            run_choices: self.run_choices.clone(),
            browser_dir: self.browser_dir.clone(),
            tab: self.tab,
            flow,
            launched: self.launched.take(),
        }
    }

    /// Restore state carried over from before a run. Unsaved settings stay
    /// unsaved (the comparison is against what was really saved).
    pub fn restore(&mut self, c: Carry) {
        self.saved = c.saved;
        self.create = c.create;
        self.create.editing = false;
        self.run_choices = c.run_choices;
        self.browser_dir = c.browser_dir;
        self.tab = c.tab;
        if let Some(name) = c.flow {
            self.select_flow(&name);
        }
        // Once history is read: did that run fail? (see `app/resume.rs`)
        self.after_run = c.launched;
    }

    /// Select a flow by name (used when returning to the UI after a run).
    pub fn select_flow(&mut self, name: &str) {
        if let Some(i) = self.catalog.flows.iter().position(|f| f.name == name) {
            self.lists[Tab::Flows.index()].select(Some(i));
        }
    }

    /// Keep the flow file just edited selected: fixing a broken flow moves
    /// it from the end of the list to its place among the flows.
    pub fn select_flow_file(&mut self, path: &std::path::Path) {
        let flows = self.catalog.flows.iter().map(|f| f.source.as_path());
        let broken = self.broken_flows().into_iter().map(|i| i.path.as_path());
        if let Some(i) = flows.chain(broken).position(|p| p == path) {
            self.lists[Tab::Flows.index()].select(Some(i));
        }
    }

    /// Flow files that could not be loaded. The Flows tab lists them after
    /// the flows, so a typo doesn't make a flow silently disappear.
    pub fn broken_flows(&self) -> Vec<&LoadIssue> {
        self.catalog
            .issues
            .iter()
            .filter(|i| i.path.extension().is_some_and(|e| e == "json"))
            .collect()
    }

    /// The broken flow file selected on the Flows tab, if that's what it is.
    pub fn selected_broken_flow(&self) -> Option<&LoadIssue> {
        let i = self.lists[Tab::Flows.index()].selected().unwrap_or(0);
        i.checked_sub(self.catalog.flows.len())
            .and_then(|j| self.broken_flows().get(j).copied())
    }

    pub(super) fn toast_broken_flow(&mut self) {
        self.toast(
            "this flow file has an error — press e to fix it",
            ToastKind::Error,
        );
    }
}
