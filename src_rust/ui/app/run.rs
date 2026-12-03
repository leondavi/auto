//! Running a flow from the UI: the Run dialog's choices, its keys, its text
//! fields and note, the check before a run (`ui::preflight`), and handing
//! the run to the CLI path.
//!
//! The UI only steps aside for a run that can start: one that can't (a
//! missing target, variable or agent) keeps the dialog open and says why.

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{resume, App, Input, Mode, ToastKind};
use crate::catalog::flow::VarDecl;
use crate::catalog::{Catalog, Flow, LinkRef};
use crate::cli::FlowArgs;
use crate::config::Autonomy;
use crate::ui::browser::{FileBrowser, Outcome};
use crate::ui::note::{NoteEditor, NoteOutcome};
use crate::ui::preflight::{self, Refusal};
use crate::ui::run_dialog::{Focus, RunDialog};
use crate::ui::text::parse_vars;
use crate::ui::Launch;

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
    /// `--note`: an instruction added to every prompt of the run.
    pub note: Option<String>,
    /// `--then`: flows to run after this one, as a chain. Nothing in the
    /// dialog sets it yet; the check before a run and the launch honour it.
    pub then: Vec<String>,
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
            note: None,
            then: Vec::new(),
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

    /// The run these choices describe, on `targets`.
    pub fn args(&self, targets: &[PathBuf], dry_run: bool) -> FlowArgs {
        FlowArgs {
            paths: targets.iter().map(|p| p.display().to_string()).collect(),
            dry_run,
            vars: self.vars.clone(),
            brand: self.brand.clone(),
            autonomy: self.autonomy,
            max_cost: self.max_cost,
            tags: self.tags.clone(),
            note: self.note.clone(),
            then: self.then.clone(),
            each: self.each,
            jobs: Some(if self.each { self.jobs } else { 1 }),
            ..FlowArgs::default()
        }
    }

    /// Forget what belonged to another flow.
    fn start_for(&mut self, flow: &str) {
        if self.flow != flow {
            self.flow = flow.to_string();
            self.vars.clear();
            self.autonomy = None;
            self.max_cost = None;
            self.note = None;
            self.then.clear();
            self.targets.clear();
        }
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

impl App {
    /// Open the Run dialog for the selected flow.
    pub(super) fn open_run_dialog(&mut self) {
        let Some(flow) = self.catalog.flows.get(self.selected()) else {
            if self.selected_broken_flow().is_some() {
                self.toast_broken_flow();
            }
            return;
        };
        // Variables, autonomy, cost cap, note and targets belong to one
        // flow; start fresh for another.
        let name = flow.name.clone();
        self.run_choices.start_for(&name);
        let dir = self
            .browser_dir
            .clone()
            .filter(|d| d.is_dir())
            .unwrap_or_else(|| self.start_dir.clone());
        let mut browser = FileBrowser::new(dir, self.start_dir.clone());
        // Files marked last time (e.g. before a dry run), if still there.
        browser.marked = self
            .run_choices
            .targets
            .iter()
            .filter(|p| p.exists())
            .cloned()
            .collect();
        self.mode = Mode::LaunchFlow(Box::new(RunDialog::new(browser)));
    }

    /// Why the selected flow can't start with these targets, if it can't.
    /// Composing reads files, so the answer is kept until a choice changes.
    pub fn run_refusal(&mut self, targets: &[PathBuf]) -> Option<Refusal> {
        let flow = self.catalog.flows.get(self.selected())?;
        let args = self.run_choices.args(targets, false);
        let key = format!("{}\n{args:?}", flow.name);
        if let Some((k, result)) = &self.run_check {
            if *k == key {
                return result.clone().err();
            }
        }
        let result = preflight::check(&self.ws, &self.catalog, flow, &args);
        self.run_check = Some((key, result.clone()));
        result.err()
    }

    pub(super) fn on_launch_key(&mut self, mut dialog: Box<RunDialog>, key: KeyEvent) -> Mode {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match self.on_option_key(key) {
                Some(OptionKey::Field(field, text)) => {
                    return Mode::RunInput(dialog, field, Input::new(&text))
                }
                Some(OptionKey::Note) => {
                    let note = self.run_choices.note.clone().unwrap_or_default();
                    return Mode::RunNote(dialog, NoteEditor::new(&note));
                }
                Some(OptionKey::Changed) => return Mode::LaunchFlow(dialog),
                None => {}
            }
        }
        let outcome = dialog.on_key(key);
        if outcome != Outcome::Stay {
            self.browser_dir = Some(dialog.browser.dir.clone());
            self.run_choices.targets = dialog.browser.marked.clone();
        }
        match outcome {
            Outcome::Stay => Mode::LaunchFlow(dialog),
            Outcome::Cancel => {
                // A chain made on the spot is for this one run only.
                self.run_choices.then.clear();
                Mode::Normal
            }
            Outcome::Run { dry_run } => match self.launch_selected(&dialog.browser.marked, dry_run)
            {
                None => Mode::Normal,
                Some(refusal) => {
                    // Stay, and make the reason (shown above the buttons)
                    // an error; back to the files when they're the fix.
                    dialog.tried = true;
                    if refusal.needs_target {
                        dialog.focus = Focus::Files;
                    }
                    Mode::LaunchFlow(dialog)
                }
            },
        }
    }

    /// The Run dialog's ctrl shortcuts for its options.
    fn on_option_key(&mut self, key: KeyEvent) -> Option<OptionKey> {
        let c = &mut self.run_choices;
        let field = |f, text: String| Some(OptionKey::Field(f, text));
        match key.code {
            KeyCode::Char('v') => field(RunField::Vars, c.vars_text()),
            KeyCode::Char('l') => field(
                RunField::MaxCost,
                c.max_cost.map(|v| format!("{v:.2}")).unwrap_or_default(),
            ),
            KeyCode::Char('t') => field(RunField::Tags, c.tags.join(", ")),
            KeyCode::Char('n') => Some(OptionKey::Note),
            KeyCode::Char('b') => {
                self.cycle_run_brand();
                Some(OptionKey::Changed)
            }
            KeyCode::Char('e') => {
                c.each = !c.each;
                Some(OptionKey::Changed)
            }
            KeyCode::Char('a') => {
                // flow default → plan → edits → full → flow default
                c.autonomy = match c.autonomy {
                    None => Some(Autonomy::Plan),
                    Some(Autonomy::Plan) => Some(Autonomy::Edits),
                    Some(Autonomy::Edits) => Some(Autonomy::Full),
                    Some(Autonomy::Full) => None,
                };
                Some(OptionKey::Changed)
            }
            KeyCode::Char('j') => {
                let i = JOB_STEPS.iter().position(|j| *j == c.jobs).unwrap_or(0);
                c.jobs = JOB_STEPS[(i + 1) % JOB_STEPS.len()];
                c.each = true; // parallelism only applies per file
                Some(OptionKey::Changed)
            }
            _ => None,
        }
    }

    /// The Run dialog's text fields (variables, cost cap, tags).
    pub(super) fn on_run_input_key(
        &mut self,
        dialog: Box<RunDialog>,
        field: RunField,
        mut input: Input,
        key: KeyEvent,
    ) -> Mode {
        match key.code {
            KeyCode::Esc => Mode::LaunchFlow(dialog),
            KeyCode::Enter => match self.apply_run_field(field, &input.value) {
                Ok(()) => Mode::LaunchFlow(dialog),
                Err(e) => {
                    self.toast(e, ToastKind::Error);
                    Mode::RunInput(dialog, field, input)
                }
            },
            _ => {
                input.edit(key);
                Mode::RunInput(dialog, field, input)
            }
        }
    }

    /// The note box: enter keeps the note (empty: no note), esc goes back.
    pub(super) fn on_run_note_key(
        &mut self,
        dialog: Box<RunDialog>,
        mut editor: NoteEditor,
        key: KeyEvent,
    ) -> Mode {
        match editor.on_key(key) {
            NoteOutcome::Stay => Mode::RunNote(dialog, editor),
            NoteOutcome::Back => Mode::LaunchFlow(dialog),
            NoteOutcome::Confirm => {
                let text = editor.text();
                let note = text.trim();
                self.run_choices.note = (!note.is_empty()).then(|| note.to_string());
                Mode::LaunchFlow(dialog)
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

    /// Launch the selected flow on `targets`, or say why it can't start
    /// (and stay in the UI).
    fn launch_selected(&mut self, targets: &[PathBuf], dry_run: bool) -> Option<Refusal> {
        if let Some(refusal) = self.run_refusal(targets) {
            return Some(refusal);
        }
        let flow = self.catalog.flows.get(self.selected())?.name.clone();
        // A chain made on the spot is recorded under `a → b`, and is used once.
        let then = std::mem::take(&mut self.run_choices.then);
        let recorded = if then.is_empty() {
            flow.clone()
        } else {
            crate::chain::arrow(
                std::iter::once(flow.as_str()).chain(then.iter().map(String::as_str)),
            )
        };
        self.launched = (!dry_run).then(|| resume::Launched {
            flow: recorded,
            // Runs from the UI run in the folder it was opened in.
            cwd: self.start_dir.display().to_string(),
            at: crate::history::now_ms(),
        });
        self.launch = Some(Launch {
            ws: self.ws.clone(),
            flow,
            args: FlowArgs {
                then,
                ..self.run_choices.args(targets, dry_run)
            },
            resume: None,
            continue_run: None,
        });
        self.quit = true;
        None
    }
}

/// What a ctrl shortcut of the Run dialog did.
enum OptionKey {
    /// Open this text field with this text.
    Field(RunField, String),
    /// Open the note editor.
    Note,
    /// An option changed; the dialog stays.
    Changed,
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
