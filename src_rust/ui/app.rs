//! UI state and keyboard handling. Rendering lives in `render.rs`,
//! `panes.rs` and `dialogs.rs`; mouse events are translated in `mouse.rs`.
//! This file only decides *what* the UI shows and how input changes it.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::ListState;

use super::browser::{FileBrowser, Outcome};
use super::create::{self, CreateState};
use super::dirs::{DirEditor, DirsOutcome};
use super::mouse::Hits;
pub use super::text::{parse_vars, Input};
use super::Launch;
use crate::catalog::flow::VarDecl;
use crate::catalog::{Catalog, Flow, LinkRef, LoadIssue};
use crate::cli::FlowArgs;
use crate::config::{Autonomy, Config, Workspace};

mod chaining;
mod confirm;
mod dash;
mod resume;
mod welcome;
use crate::scan::{self, Detection};
use crate::settings::{self, Kind, Setting};
pub use resume::{ago, ResumeOffer, RunHistory};

/// How long a toast message stays visible.
const TOAST_TTL: Duration = Duration::from_secs(4);

/// The top-level tabs, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Flows,
    Create,
    Prompts,
    Skills,
    Brands,
    Settings,
}

impl Tab {
    pub const ALL: [Tab; 6] = [
        Tab::Flows,
        Tab::Create,
        Tab::Prompts,
        Tab::Skills,
        Tab::Brands,
        Tab::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Flows => "Flows",
            Tab::Create => "Create",
            Tab::Prompts => "Prompts",
            Tab::Skills => "Skills",
            Tab::Brands => "Brands",
            Tab::Settings => "Settings",
        }
    }

    fn index(self) -> usize {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// Options chosen in the Run dialog; remembered between runs.
#[derive(Debug, Clone)]
pub struct RunChoices {
    /// Agent for this run (`None` = the flow's / default agent).
    pub brand: Option<String>,
    /// One run per marked file instead of one run for all.
    pub each: bool,
    /// Parallel runs when `each` is on.
    pub jobs: usize,
    /// `--tag` labels (kept from flow to flow, like the agent).
    pub tags: Vec<String>,
    /// The flow the choices below were made for: they are cleared when
    /// the dialog opens for another flow.
    pub flow: String,
    /// `--var` values.
    pub vars: Vec<(String, String)>,
    /// `--autonomy` (`None` = the flow's / configured autonomy).
    pub autonomy: Option<Autonomy>,
    /// `--max-cost` in US dollars (`None` = the flow's cap, if any).
    pub max_cost: Option<f64>,
    /// Files marked last time, marked again when the dialog reopens (so a
    /// dry run can be followed by the real run on the same files).
    pub targets: Vec<PathBuf>,
}

impl Default for RunChoices {
    fn default() -> Self {
        RunChoices {
            brand: None,
            each: false,
            jobs: 1,
            tags: Vec::new(),
            flow: String::new(),
            vars: Vec::new(),
            autonomy: None,
            max_cost: None,
            targets: Vec::new(),
        }
    }
}

impl RunChoices {
    /// The variables as the Variables box shows them: `key=value`, quoted
    /// when the value is empty or has spaces, so they read back the same.
    pub fn vars_text(&self) -> String {
        self.vars
            .iter()
            .map(|(k, v)| {
                if v.is_empty() || v.contains(char::is_whitespace) {
                    format!("{k}=\"{v}\"")
                } else {
                    format!("{k}={v}")
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// A text field of the Run dialog, edited in a box on top of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunField {
    /// `key=value …` (ctrl+v)
    Vars,
    /// A spending cap in US dollars (ctrl+l)
    MaxCost,
    /// Labels for the dashboard (ctrl+t)
    Tags,
}

/// Parallelism levels offered by ctrl+j in the Run dialog.
const JOB_STEPS: [usize; 4] = [1, 2, 4, 8];

/// Modal state: what the keyboard currently controls.
#[derive(Debug, Clone)]
pub enum Mode {
    Normal,
    /// Editing the text value of the selected setting.
    EditSetting(Input),
    /// Picking target files in the browser before running the selected flow.
    LaunchFlow(Box<FileBrowser>),
    /// Editing one of the Run dialog's text fields on top of it.
    RunInput(Box<FileBrowser>, RunField, Input),
    /// Managing the folder list of a Directories setting.
    EditDirs(Box<DirEditor>),
    ConfirmReset,
    ConfirmQuit,
    /// First launch on macOS/Linux: may auto create `~/.auto`?
    ConfirmCreateHome,
    /// First launch on Windows: create a personal folder (path editable)
    /// or keep using the repo folder.
    ChooseHome(Input),
    /// Export the named flow into the agents' native formats.
    ConfirmExport(String),
    /// Start the dashboard: in the background, or while the UI is open?
    DashboardStart,
    /// A background dashboard is running: open it or stop it.
    DashboardRunning(crate::dashboard::background::Info),
    /// A run failed or was interrupted: continue it (`auto resume`)?
    ResumeRun(Box<ResumeOffer>),
    /// Typing the note to resume that run with.
    ResumeNote(Box<ResumeOffer>, Input),
    /// Building or editing a chain (`c` on the Flows tab).
    ChainBuilder(Box<super::chain_builder::ChainBuilder>),
    Help,
}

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
    pub lists: [ListState; 6],
    pub settings: Vec<Setting>,
    /// Vertical scroll of the right-hand preview pane.
    pub preview_scroll: u16,
    /// Flows tab: show the fully composed prompt instead of the summary.
    pub show_composed: bool,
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
    /// Run dialog options (agent, one-per-file, parallelism).
    pub run_choices: RunChoices,
    /// Last folder the file browser showed, reused on the next run.
    browser_dir: Option<PathBuf>,
    /// This home's background dashboard, as last seen (refreshed on tick).
    pub bg_dashboard: Option<crate::dashboard::background::Info>,
    dashboard_checked: Instant,
    /// Selected button of the open confirm dialog (and which dialog).
    focus: (Option<std::mem::Discriminant<Mode>>, usize),
    /// Recorded runs, read in the background (see `app/resume.rs`).
    pub history: RunHistory,
    /// The run just launched (carried across it)…
    launched: Option<resume::Launched>,
    /// …and, back in the UI, the one to look for once history is read.
    after_run: Option<resume::Launched>,
    /// A chain to run once, riding along with the open Run dialog.
    chain_run: Option<chaining::PendingChain>,
}

impl App {
    pub fn new(ws: Workspace) -> App {
        let catalog = Catalog::load(&ws);
        let settings = settings::all(&ws.config);
        let ws_default_brand = ws.config.default_brand.clone();
        let mut app = App {
            saved: ws.config.clone(),
            ws,
            catalog,
            tab: Tab::Flows,
            lists: Default::default(),
            settings,
            preview_scroll: 0,
            show_composed: false,
            mode: Mode::Normal,
            toast: None,
            scan: None,
            scan_rx: None,
            scan_started: Instant::now(),
            pending_edit: None,
            launch: None,
            quit: false,
            hits: Hits::default(),
            create: CreateState::new(ws_default_brand),
            run_choices: RunChoices::default(),
            start_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            browser_dir: None,
            bg_dashboard: None,
            dashboard_checked: Instant::now(),
            focus: (None, 0),
            history: RunHistory::default(),
            launched: None,
            after_run: None,
            chain_run: None,
        };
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
                    self.toast(format!("{found} agent CLIs found"), ToastKind::Info);
                }
            }
        }
        if self
            .toast
            .as_ref()
            .is_some_and(|(_, _, at)| at.elapsed() > TOAST_TTL)
        {
            self.toast = None;
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>, kind: ToastKind) {
        self.toast = Some((msg.into(), kind, Instant::now()));
    }

    /// Re-read `auto.config.json` after it was edited by hand. Unsaved UI
    /// changes are dropped in favour of the file, which the user just saved.
    pub fn reload_config(&mut self) {
        match Workspace::load(Some(&self.ws.home)) {
            Ok(ws) => {
                self.ws = ws;
                self.saved = self.ws.config.clone();
                self.reload();
                self.start_scan();
            }
            Err(e) => self.toast(format!("config not reloaded: {e:#}"), ToastKind::Error),
        }
    }

    /// Reload catalog and setting list after a config or file change.
    pub fn reload(&mut self) {
        self.catalog = Catalog::load(&self.ws);
        self.settings = settings::all(&self.ws.config);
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
        self.attach_chain_run();
        // A dialog that closed forgets its selection, so the next one of
        // the same kind opens on its (safe) default button again.
        if self.confirm().is_none() {
            self.focus = (None, 0);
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
            Mode::LaunchFlow(browser) => self.on_launch_key(browser, key),
            Mode::RunInput(browser, field, input) => {
                self.on_run_input_key(browser, field, input, key)
            }
            Mode::EditDirs(editor) => self.on_dirs_key(editor, key),
            Mode::ResumeRun(offer) => self.on_resume_key(offer, key),
            Mode::ResumeNote(offer, input) => self.on_resume_note_key(offer, input, key),
            Mode::ChainBuilder(b) => self.on_chain_key(b, key),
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
            Mode::Help => Mode::Normal,
        };
    }

    fn on_normal_key(&mut self, key: KeyEvent) {
        if self.tab == Tab::Create && self.on_create_key(key) {
            return;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.request_quit(),
            KeyCode::Char('?') => self.mode = Mode::Help,
            KeyCode::Char('w') => self.open_dashboard(),
            KeyCode::Tab => self.switch_tab(1),
            KeyCode::BackTab => self.switch_tab(Tab::ALL.len() - 1),
            KeyCode::Char(c @ '1'..='6') => self.set_tab(Tab::ALL[c as usize - '1' as usize]),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::PageDown => self.preview_scroll = self.preview_scroll.saturating_add(10),
            KeyCode::PageUp => self.preview_scroll = self.preview_scroll.saturating_sub(10),
            KeyCode::Char('s') => self.save(),
            // On the Flows tab, R continues the selected flow's last run.
            KeyCode::Char('R') if self.tab == Tab::Flows => self.offer_selected_run(),
            KeyCode::Char('R') => self.mode = Mode::ConfirmReset,
            KeyCode::Char('e') => self.edit_selected_file(),
            _ => self.on_tab_key(key),
        }
    }

    /// Keys whose meaning depends on the active tab.
    fn on_tab_key(&mut self, key: KeyEvent) {
        match (self.tab, key.code) {
            (Tab::Flows, KeyCode::Enter) => self.open_run_dialog(),
            (Tab::Flows, KeyCode::Char('c')) => self.open_chain_builder(),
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
                self.preview_scroll = 0;
            }
            (Tab::Brands, KeyCode::Char('r')) if !self.scanning() => self.start_scan(),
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

    /// Open the Run dialog for the selected flow.
    fn open_run_dialog(&mut self) {
        let Some(flow) = self.catalog.flows.get(self.selected()) else {
            if self.selected_broken_flow().is_some() {
                self.toast_broken_flow();
            }
            return;
        };
        // Variables, autonomy, cost cap and targets belong to one flow;
        // start fresh for another.
        if self.run_choices.flow != flow.name {
            let c = &mut self.run_choices;
            c.flow = flow.name.clone();
            c.vars.clear();
            c.autonomy = None;
            c.max_cost = None;
            c.targets.clear();
        }
        let dir = self
            .browser_dir
            .clone()
            .unwrap_or_else(|| self.start_dir.clone());
        let dir = if dir.is_dir() {
            dir
        } else {
            self.start_dir.clone()
        };
        let mut browser = FileBrowser::new(dir, self.start_dir.clone());
        // Files marked last time (e.g. before a dry run), if still there.
        browser.marked = self
            .run_choices
            .targets
            .iter()
            .filter(|p| p.exists())
            .cloned()
            .collect();
        self.mode = Mode::LaunchFlow(Box::new(browser));
    }

    /// The Run dialog's text fields (variables, cost cap, tags).
    fn on_run_input_key(
        &mut self,
        browser: Box<FileBrowser>,
        field: RunField,
        mut input: Input,
        key: KeyEvent,
    ) -> Mode {
        match key.code {
            KeyCode::Esc => Mode::LaunchFlow(browser),
            KeyCode::Enter => match self.apply_run_field(field, &input.value) {
                Ok(()) => Mode::LaunchFlow(browser),
                Err(e) => {
                    self.toast(e, ToastKind::Error);
                    Mode::RunInput(browser, field, input)
                }
            },
            _ => {
                input.edit(key);
                Mode::RunInput(browser, field, input)
            }
        }
    }

    fn apply_run_field(&mut self, field: RunField, text: &str) -> Result<(), String> {
        let text = text.trim();
        match field {
            RunField::Vars => self.run_choices.vars = parse_vars(text),
            RunField::MaxCost if text.is_empty() => self.run_choices.max_cost = None,
            RunField::MaxCost => {
                let usd = text
                    .trim_start_matches('$')
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| *v > 0.0 && v.is_finite())
                    .ok_or(
                        "expected an amount in US dollars, e.g. 2.50 (empty: no cap of your own)",
                    )?;
                self.run_choices.max_cost = Some(usd);
            }
            RunField::Tags => {
                let tags: Vec<String> = text
                    .split([',', ' '])
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_string)
                    .collect();
                if let Some(bad) = tags.iter().find(|t| !crate::history::valid_tag(t)) {
                    return Err(format!(
                        "'{bad}' can't be a tag: 1–40 letters, digits or - _ . / : @ +"
                    ));
                }
                self.run_choices.tags = tags;
            }
        }
        Ok(())
    }

    fn on_launch_key(&mut self, mut browser: Box<FileBrowser>, key: KeyEvent) -> Mode {
        // Run options first: ctrl+b agent, ctrl+e one-per-file, ctrl+j jobs,
        // ctrl+a autonomy; ctrl+v / ctrl+l / ctrl+t open a text field.
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            let field = match key.code {
                KeyCode::Char('v') => Some((RunField::Vars, self.run_choices.vars_text())),
                KeyCode::Char('l') => Some((
                    RunField::MaxCost,
                    self.run_choices
                        .max_cost
                        .map(|c| format!("{c:.2}"))
                        .unwrap_or_default(),
                )),
                KeyCode::Char('t') => Some((RunField::Tags, self.run_choices.tags.join(", "))),
                _ => None,
            };
            if let Some((field, text)) = field {
                return Mode::RunInput(browser, field, Input::new(&text));
            }
            let handled = match key.code {
                KeyCode::Char('b') => {
                    self.cycle_run_brand();
                    true
                }
                KeyCode::Char('e') => {
                    self.run_choices.each = !self.run_choices.each;
                    true
                }
                KeyCode::Char('a') => {
                    // flow default → plan → edits → full → flow default
                    self.run_choices.autonomy = match self.run_choices.autonomy {
                        None => Some(Autonomy::Plan),
                        Some(Autonomy::Plan) => Some(Autonomy::Edits),
                        Some(Autonomy::Edits) => Some(Autonomy::Full),
                        Some(Autonomy::Full) => None,
                    };
                    true
                }
                KeyCode::Char('j') => {
                    let i = JOB_STEPS
                        .iter()
                        .position(|j| *j == self.run_choices.jobs)
                        .unwrap_or(0);
                    self.run_choices.jobs = JOB_STEPS[(i + 1) % JOB_STEPS.len()];
                    self.run_choices.each = true; // parallelism only applies per file
                    true
                }
                _ => false,
            };
            if handled {
                return Mode::LaunchFlow(browser);
            }
        }
        match browser.on_key(key) {
            Outcome::Stay => Mode::LaunchFlow(browser),
            Outcome::Cancel => {
                self.browser_dir = Some(browser.dir.clone());
                self.run_choices.targets = browser.marked.clone();
                Mode::Normal
            }
            Outcome::Run { dry_run } => {
                self.browser_dir = Some(browser.dir.clone());
                self.run_choices.targets = browser.marked.clone();
                let paths = browser
                    .marked
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect();
                if self.launch_selected(paths, dry_run) {
                    Mode::Normal
                } else {
                    Mode::LaunchFlow(browser) // e.g. a required variable is missing
                }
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
                self.reload();
                self.toast(format!("flow {name} saved"), ToastKind::Success);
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
        if tab == Tab::Flows {
            self.refresh_history_if_stale();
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
        match settings::unset(&mut self.ws.config, &key) {
            Ok(()) => {
                self.after_setting_change(&key);
                self.toast(format!("{key} restored to default"), ToastKind::Info);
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
        let note = if det.found() { "" } else { " (not installed!)" };
        let kind = if det.found() {
            ToastKind::Success
        } else {
            ToastKind::Error
        };
        self.toast(
            format!("default brand → {}{note} · press s to save", det.name),
            kind,
        );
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
            Tab::Create => None,
        };
    }

    /// Cycle the Run dialog's agent: flow default → each installed agent.
    fn cycle_run_brand(&mut self) {
        let installed: Vec<String> = match &self.scan {
            Some(scan) => scan
                .iter()
                .filter(|d| d.found())
                .map(|d| d.id.clone())
                .collect(),
            None => crate::brands::ids(&self.ws.config),
        };
        let next = match &self.run_choices.brand {
            None => installed.first().cloned(),
            Some(cur) => installed
                .iter()
                .position(|b| b == cur)
                .and_then(|i| installed.get(i + 1))
                .cloned(),
        };
        self.run_choices.brand = next;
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
                CreateState::new(self.ws.config.default_brand.clone()),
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

    /// Launch the selected flow; false (with a toast) when it can't start.
    fn launch_selected(&mut self, paths: Vec<String>, dry_run: bool) -> bool {
        let Some(flow) = self.catalog.flows.get(self.selected()) else {
            return false;
        };
        let choices = self.run_choices.clone();
        let missing = missing_vars(&self.catalog, flow, &choices);
        if !missing.is_empty() {
            self.toast(
                format!("set {} first — press ctrl+v", missing.join(", ")),
                ToastKind::Error,
            );
            return false;
        }
        let args = FlowArgs {
            paths,
            dry_run,
            vars: choices.vars,
            brand: choices.brand,
            autonomy: choices.autonomy,
            max_cost: choices.max_cost,
            tags: choices.tags,
            each: choices.each,
            jobs: Some(if choices.each { choices.jobs } else { 1 }),
            ..FlowArgs::default()
        };
        self.launched = (!dry_run).then(|| resume::Launched {
            flow: flow.name.clone(),
            // Runs from the UI run in the folder it was opened in.
            cwd: self.start_dir.display().to_string(),
            at: crate::history::now_ms(),
        });
        self.launch = Some(Launch {
            ws: self.ws.clone(),
            flow: flow.name.clone(),
            args,
            resume: None,
            continue_run: None,
        });
        self.quit = true;
        true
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

/// The variables a run of `flow` takes, each with whether it needs a
/// value: the flow's own and, for a chain, its links' (except those a
/// link sets itself).
pub fn run_vars(cat: &Catalog, flow: &Flow) -> Vec<(VarDecl, bool)> {
    let required = crate::chain::required_vars(flow, cat);
    let mut vars: Vec<VarDecl> = flow.vars.clone();
    for spec in flow.chain.iter().map(LinkRef::spec) {
        let Some(link) = cat.flow(&spec.flow) else {
            continue;
        };
        for v in &link.vars {
            if !spec.vars.contains_key(&v.name) && !vars.iter().any(|o| o.name == v.name) {
                vars.push(v.clone());
            }
        }
    }
    vars.into_iter()
        .map(|v| {
            let needed = required.contains(&v.name);
            (v, needed)
        })
        .collect()
}

/// Required variables of `flow` (of a chain: also its links' ones) that
/// have no value yet.
pub fn missing_vars(cat: &Catalog, flow: &Flow, choices: &RunChoices) -> Vec<String> {
    crate::chain::required_vars(flow, cat)
        .into_iter()
        .filter(|name| !choices.vars.iter().any(|(k, _)| k == name))
        .collect()
}
