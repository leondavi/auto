//! The Run wizard: running a flow from the UI in three steps, forward and
//! back until the run.
//!
//! 1. **What to work on**: big choices first (this folder, files chosen
//!    in the browser, no files, the flow's own files), and one run per
//!    file or one for all.
//! 2. **Settings**: a form with one field per variable, then the note,
//!    agent, model, autonomy, parallel runs, files per agent, cost cap and
//!    tags; "More options" adds retries, fallback agents, a timeout, an
//!    extra check and folders.
//! 3. **Review**: what will happen, the equivalent command line, and the
//!    Back / Dry run / Run buttons.
//!
//! This file holds the wizard's state and its keys; `steps.rs` says what
//! each step shows, what it is missing, and how a setting changes. The
//! choices themselves live in the app's `RunChoices` (remembered per
//! flow); the app checks the run before it starts (`ui::preflight`).

mod steps;

pub use steps::{
    about_of, buttons, choice_text, command_line, duration, label_of, review_facts,
    rows as step_rows, summary, value_of, Tone, MORE,
};

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::app::RunChoices;
use super::browser::{FileBrowser, Outcome as BrowserOutcome};
use super::note::{NoteEditor, NoteOutcome};
use super::preflight::{FixAt, Refusal};
use super::text::Input;
use crate::catalog::flow::VarDecl;
use crate::catalog::Flow;
use crate::config::Autonomy;

/// The wizard's steps, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    What,
    Settings,
    Review,
}

impl Step {
    pub const ALL: [Step; 3] = [Step::What, Step::Settings, Step::Review];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The step's name in the step bar.
    pub fn title(self) -> &'static str {
        match self {
            Step::What => "What to work on",
            Step::Settings => "Settings",
            Step::Review => "Review",
        }
    }

    /// A shorter name, for narrow screens.
    pub fn short(self) -> &'static str {
        match self {
            Step::What => "What",
            Step::Settings => "Settings",
            Step::Review => "Review",
        }
    }

    fn next(self) -> Option<Step> {
        Step::ALL.get(self.index() + 1).copied()
    }

    fn prev(self) -> Option<Step> {
        self.index().checked_sub(1).map(|i| Step::ALL[i])
    }
}

/// What the run works on. Remembered per flow (in `RunChoices`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Target {
    /// Nothing chosen yet.
    #[default]
    Unset,
    /// The folder the UI was opened in.
    Here,
    /// The files and folders marked in the browser.
    Files,
    /// Nothing: the flow doesn't work on files.
    NoFiles,
    /// The flow's own `files`.
    FlowFiles,
}

/// What the wizard needs to know about the flow it runs, gathered by the
/// app each time (the flow list can reload under it).
#[derive(Debug, Clone)]
pub struct Ctx {
    pub flow: Flow,
    /// A chain's links: a saved chain's, or the flow and the flows run
    /// after it (`--then`). Empty for a plain flow.
    pub links: Vec<String>,
    /// The variables the run takes, each with whether it needs a value.
    pub vars: Vec<(VarDecl, bool)>,
    /// The prompts work on a target (`{{path}}`).
    pub needs_target: bool,
    /// The files the run works on when none are given (`files`).
    pub own_files: Vec<String>,
    /// Agents to cycle through (the installed ones).
    pub agents: Vec<String>,
    pub default_brand: String,
    /// The model configured for each agent (`brands.<id>.model`), which a
    /// run uses when the flow names none.
    pub models: Vec<(String, String)>,
    pub default_autonomy: Autonomy,
    /// Where the UI was opened: "this folder".
    pub start_dir: PathBuf,
    /// The flow's prompts name every file (`{{files}}`), so one agent can
    /// take several (`--batch`).
    pub can_batch: bool,
}

impl Ctx {
    pub fn is_chain(&self) -> bool {
        !self.links.is_empty()
    }
}

/// A row of a step that takes the keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// One of the "what to work on" choices.
    Choice(Target),
    /// One run for all the files, one per file, or a few files per agent.
    Each,
    /// A setting.
    Field(Field),
    /// Show (or hide) the less common settings.
    More,
    Button(Button),
}

/// A setting on the Settings step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field {
    /// A variable of the flow (or of a chain's links), by name.
    Var(String),
    Note,
    Agent,
    Model,
    Autonomy,
    /// Parallel runs (only with one run per file).
    Jobs,
    /// Files per agent (only when files are batched).
    Batch,
    MaxCost,
    Tags,
    // Under "More options":
    Retries,
    Fallback,
    Timeout,
    Check,
    Dirs,
    ReadDirs,
}

impl Field {
    /// Edited as a line of text (the others cycle, or open the note).
    fn is_text(&self) -> bool {
        matches!(
            self,
            Field::Var(_)
                | Field::Model
                | Field::MaxCost
                | Field::Tags
                | Field::Fallback
                | Field::Timeout
                | Field::Check
                | Field::Dirs
                | Field::ReadDirs
        )
    }
}

/// The buttons at the bottom of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Cancel,
    Back,
    Next,
    /// Leave the file browser (marks kept).
    Done,
    DryRun,
    Run,
}

/// What the app should do after a key or click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Stay,
    Cancel,
    Run { dry_run: bool },
}

/// The wizard's own state; the choices live in `RunChoices`.
#[derive(Debug, Clone)]
pub struct RunWizard {
    pub step: Step,
    /// The furthest step reached: the step bar lets you click back to it.
    pub reached: Step,
    /// The focused row of each step, kept when moving back and forth.
    cursors: [usize; 3],
    /// The browser behind "Choose files or folders…" (its marks are kept).
    pub browser: FileBrowser,
    /// The browser is open on step 1.
    pub browsing: bool,
    /// A text setting being edited in place.
    pub editing: Option<(Field, Input)>,
    /// The note editor, open on top of the wizard.
    pub note: Option<NoteEditor>,
    /// The user tried to go on while something was missing: the reason is
    /// shown as an error rather than a hint.
    pub tried: bool,
    /// Why the value just typed can't be used.
    pub error: Option<String>,
    /// How far the Review step is scrolled (it can be longer than the
    /// screen: many warnings, say).
    pub review_scroll: u16,
}

impl RunWizard {
    /// A wizard on step 1. Choices `remembered` for this flow (after a dry
    /// run, say) let every step be clicked at once.
    pub fn new(
        browser: FileBrowser,
        ctx: &Ctx,
        choices: &mut RunChoices,
        remembered: bool,
    ) -> RunWizard {
        if choices.target == Target::Unset {
            choices.target = steps::default_target(ctx);
        }
        // Options set under "More options" stay in sight.
        choices.more |= choices.has_more();
        // Batches need prompts that name every file.
        if !ctx.can_batch {
            choices.batch = None;
        }
        let mut w = RunWizard {
            step: Step::What,
            reached: Step::What,
            cursors: [0; 3],
            browser,
            browsing: false,
            editing: None,
            note: None,
            tried: false,
            error: None,
            review_scroll: 0,
        };
        let complete = w.missing(Step::What, ctx, choices).is_none();
        if complete && remembered {
            w.reached = Step::Review;
        }
        w.cursors[0] = if complete {
            w.button_row(Button::Next, ctx, choices)
        } else {
            0
        };
        w
    }

    // ----- what the steps show ----------------------------------------------

    /// The focusable rows of the current step.
    pub fn rows(&self, ctx: &Ctx, choices: &RunChoices) -> Vec<Row> {
        steps::rows(self.step, self.browsing, ctx, choices)
    }

    /// The focused row (an index into [`RunWizard::rows`]).
    pub fn cursor(&self) -> usize {
        self.cursors[self.step.index()]
    }

    fn set_cursor(&mut self, i: usize) {
        self.cursors[self.step.index()] = i;
    }

    /// Where `button` is among the current step's rows (else the last row).
    fn button_row(&self, button: Button, ctx: &Ctx, choices: &RunChoices) -> usize {
        let rows = self.rows(ctx, choices);
        rows.iter()
            .position(|r| *r == Row::Button(button))
            .unwrap_or(rows.len().saturating_sub(1))
    }

    /// Why `step` can't be left forward yet, if it can't.
    pub fn missing(&self, step: Step, ctx: &Ctx, choices: &RunChoices) -> Option<String> {
        steps::missing(step, ctx, choices, &self.browser.marked)
    }

    /// The first step before `upto` that is missing something.
    pub fn first_missing(&self, upto: Step, ctx: &Ctx, choices: &RunChoices) -> Option<Step> {
        Step::ALL
            .into_iter()
            .take_while(|s| *s < upto)
            .find(|s| self.missing(*s, ctx, choices).is_some())
    }

    /// The paths the run gets as `--path` (none: the flow's own files, or
    /// no files at all).
    pub fn targets(&self, ctx: &Ctx, choices: &RunChoices) -> Vec<PathBuf> {
        match choices.target {
            Target::Here => vec![ctx.start_dir.clone()],
            Target::Files => self.browser.marked.clone(),
            Target::Unset | Target::NoFiles | Target::FlowFiles => Vec::new(),
        }
    }

    // ----- moving between steps -----------------------------------------------

    /// Forward, unless this step is missing something (then say why).
    pub fn next(&mut self, ctx: &Ctx, choices: &RunChoices) {
        if self.missing(self.step, ctx, choices).is_some() {
            self.tried = true;
            return;
        }
        if let Some(next) = self.step.next() {
            self.enter(next, ctx, choices);
        }
    }

    /// Back one step (nothing is lost).
    pub fn back(&mut self, ctx: &Ctx, choices: &RunChoices) {
        if let Some(prev) = self.step.prev() {
            self.enter(prev, ctx, choices);
        }
    }

    /// Jump to a step already reached: back at once, forward through the
    /// steps between (stopping at one that is missing something).
    pub fn go_to(&mut self, step: Step, ctx: &Ctx, choices: &RunChoices) {
        if step > self.reached {
            return;
        }
        if step <= self.step {
            self.enter(step, ctx, choices);
            return;
        }
        match self.first_missing(step, ctx, choices) {
            Some(stuck) if stuck < step => self.show_missing(stuck, ctx, choices),
            _ => self.enter(step, ctx, choices),
        }
    }

    /// Go to `step` and show what it is missing as an error.
    pub fn show_missing(&mut self, step: Step, ctx: &Ctx, choices: &RunChoices) {
        self.enter(step, ctx, choices);
        self.tried = true;
    }

    /// After the check before a run said no: go where it is fixed.
    pub fn refused(&mut self, refusal: &Refusal, ctx: &Ctx, choices: &RunChoices) {
        let step = match refusal.fix {
            FixAt::Targets => Step::What,
            FixAt::Settings => Step::Settings,
            FixAt::Elsewhere => Step::Review,
        };
        self.reached = self.reached.max(step);
        self.show_missing(step, ctx, choices);
    }

    /// Show `step`: Review opens on Run, another step on its first row
    /// the first time and where it was left after that.
    fn enter(&mut self, step: Step, ctx: &Ctx, choices: &RunChoices) {
        let first_visit = step > self.reached;
        self.step = step;
        self.reached = self.reached.max(step);
        self.browsing = false;
        self.editing = None;
        self.tried = false;
        self.error = None;
        self.review_scroll = 0;
        if step == Step::Review {
            let run = self.button_row(Button::Run, ctx, choices);
            self.set_cursor(run);
        } else if first_visit {
            self.set_cursor(steps::entry_row(step, ctx, choices));
        }
    }

    // ----- keys ---------------------------------------------------------------

    /// One key, wherever the keyboard is in the wizard.
    pub fn on_key(&mut self, key: KeyEvent, ctx: &Ctx, choices: &mut RunChoices) -> Action {
        if self.note.is_some() {
            self.on_note_key(key, choices);
            return Action::Stay;
        }
        if self.editing.is_some() {
            self.on_edit_key(key, choices);
            return Action::Stay;
        }
        if let Some(action) = self.on_shortcut(key, ctx, choices) {
            return action;
        }
        if self.browsing {
            self.on_browser_key(key, ctx, choices);
            return Action::Stay;
        }
        self.on_row_key(key, ctx, choices)
    }

    /// Keys that work on every step: ctrl+r / ctrl+d run, alt+← / alt+→
    /// back and next (the Back / Next buttons), alt+1..3 a step.
    fn on_shortcut(
        &mut self,
        key: KeyEvent,
        ctx: &Ctx,
        choices: &mut RunChoices,
    ) -> Option<Action> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            // From the browser: the files marked are what the run works on.
            KeyCode::Char(c @ ('r' | 'd')) if ctrl => {
                self.close_browser(ctx, choices);
                return Some(Action::Run { dry_run: c == 'd' });
            }
            KeyCode::Left if alt && self.browsing => self.close_browser(ctx, choices),
            KeyCode::Left if alt => self.back(ctx, choices),
            KeyCode::Right if alt => {
                self.close_browser(ctx, choices);
                self.next(ctx, choices);
            }
            KeyCode::Char(c @ '1'..='3') if alt => {
                let step = Step::ALL[c as usize - '1' as usize];
                self.go_to(step, ctx, choices);
            }
            _ => return None,
        }
        Some(Action::Stay)
    }

    /// Keys on a step's rows and buttons.
    fn on_row_key(&mut self, key: KeyEvent, ctx: &Ctx, choices: &mut RunChoices) -> Action {
        let rows = self.rows(ctx, choices);
        let last = rows.len().saturating_sub(1);
        let cur = self.cursor().min(last);
        let on_button = matches!(rows.get(cur), Some(Row::Button(_)));
        let prev_is_button = cur > 0 && matches!(rows.get(cur - 1), Some(Row::Button(_)));
        match key.code {
            // The review scrolls; its buttons are walked with ←→.
            KeyCode::Up | KeyCode::PageUp if self.step == Step::Review => {
                self.scroll_review(if key.code == KeyCode::Up { -1 } else { -8 })
            }
            KeyCode::Down | KeyCode::PageDown if self.step == Step::Review => {
                self.scroll_review(if key.code == KeyCode::Down { 1 } else { 8 })
            }
            KeyCode::Up => self.set_cursor(cur.saturating_sub(1)),
            KeyCode::Down => self.set_cursor((cur + 1).min(last)),
            KeyCode::Tab => self.set_cursor(if cur >= last { 0 } else { cur + 1 }),
            KeyCode::BackTab => self.set_cursor(if cur == 0 { last } else { cur - 1 }),
            KeyCode::Home => self.set_cursor(0),
            KeyCode::End => self.set_cursor(last),
            // On the buttons the arrows walk along them, and past the
            // first or last one to the step before or after.
            KeyCode::Left if on_button && prev_is_button => self.set_cursor(cur - 1),
            KeyCode::Right if on_button && cur < last => self.set_cursor(cur + 1),
            KeyCode::Left => self.back(ctx, choices),
            KeyCode::Right => self.next(ctx, choices),
            KeyCode::Esc if self.step == Step::What => return Action::Cancel,
            KeyCode::Esc => self.back(ctx, choices),
            KeyCode::Char('.') if self.step == Step::What => {
                self.choose(Target::Here, ctx, choices)
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(row) = rows.get(cur).cloned() {
                    return self.activate(row, ctx, choices);
                }
            }
            _ => {}
        }
        Action::Stay
    }

    /// A click on row `idx`: the file browser's row when it is open, else
    /// the step's row (focused and used at once).
    pub fn click(&mut self, idx: usize, ctx: &Ctx, choices: &mut RunChoices) -> Action {
        if self.note.is_some() || self.editing.is_some() {
            return Action::Stay;
        }
        if self.browsing {
            if self.browser.state.selected() == Some(idx) {
                self.browser.activate();
            } else {
                self.browser.select(idx);
            }
            return Action::Stay;
        }
        let rows = self.rows(ctx, choices);
        let Some(row) = rows.get(idx).cloned() else {
            return Action::Stay;
        };
        self.set_cursor(idx);
        self.activate(row, ctx, choices)
    }

    /// Enter (or a click) on a row.
    fn activate(&mut self, row: Row, ctx: &Ctx, choices: &mut RunChoices) -> Action {
        match row {
            Row::Choice(Target::Files) => self.browsing = true,
            Row::Choice(target) => self.choose(target, ctx, choices),
            Row::Each => {
                steps::cycle_split(ctx, choices);
                self.tried = false;
            }
            Row::More => choices.more = !choices.more,
            Row::Field(field) => self.begin_edit(field, ctx, choices),
            Row::Button(button) => return self.press(button, ctx, choices),
        }
        Action::Stay
    }

    fn press(&mut self, button: Button, ctx: &Ctx, choices: &mut RunChoices) -> Action {
        match button {
            Button::Cancel => return Action::Cancel,
            Button::Back => self.back(ctx, choices),
            Button::Next => self.next(ctx, choices),
            Button::Done => self.close_browser(ctx, choices),
            Button::DryRun => return Action::Run { dry_run: true },
            Button::Run => return Action::Run { dry_run: false },
        }
        Action::Stay
    }

    /// Pick what to work on; the focus moves to Next.
    fn choose(&mut self, target: Target, ctx: &Ctx, choices: &mut RunChoices) {
        choices.target = target;
        self.tried = false;
        let next = self.button_row(Button::Next, ctx, choices);
        self.set_cursor(next);
    }

    // ----- the file browser -----------------------------------------------------

    fn on_browser_key(&mut self, key: KeyEvent, ctx: &Ctx, choices: &mut RunChoices) {
        if self.browser.on_key(key) == BrowserOutcome::Cancel {
            self.close_browser(ctx, choices);
        }
    }

    /// Back to the choices: with files marked, they are what the run works
    /// on.
    fn close_browser(&mut self, ctx: &Ctx, choices: &mut RunChoices) {
        if !self.browsing {
            return;
        }
        self.browsing = false;
        if self.browser.marked.is_empty() {
            let files = self
                .rows(ctx, choices)
                .iter()
                .position(|r| *r == Row::Choice(Target::Files))
                .unwrap_or(0);
            self.set_cursor(files);
        } else {
            self.choose(Target::Files, ctx, choices);
        }
    }

    // ----- settings -----------------------------------------------------------------

    /// Enter on a setting: edit it in place, open the note, or cycle it.
    fn begin_edit(&mut self, field: Field, ctx: &Ctx, choices: &mut RunChoices) {
        self.error = None;
        self.tried = false;
        if field.is_text() {
            let text = steps::text_of(&field, choices);
            self.editing = Some((field, Input::new(&text)));
            return;
        }
        match field {
            Field::Note => {
                let note = choices.note.clone().unwrap_or_default();
                self.note = Some(NoteEditor::new(&note));
            }
            Field::Agent => steps::cycle_agent(ctx, choices),
            Field::Autonomy => steps::cycle_autonomy(choices),
            Field::Jobs => steps::cycle_jobs(choices),
            Field::Batch => steps::cycle_batch(choices),
            Field::Retries => steps::cycle_retries(choices),
            _ => {}
        }
    }

    /// A setting edited in place: enter keeps the value (if it can be
    /// used), esc leaves it as it was.
    fn on_edit_key(&mut self, key: KeyEvent, choices: &mut RunChoices) {
        let Some((field, input)) = self.editing.as_mut() else {
            return;
        };
        match key.code {
            KeyCode::Esc => {
                self.editing = None;
                self.error = None;
            }
            KeyCode::Enter => match steps::apply_text(field, &input.value, choices) {
                Ok(()) => {
                    self.editing = None;
                    self.error = None;
                }
                Err(e) => self.error = Some(e),
            },
            _ => {
                input.edit(key);
                self.error = None;
            }
        }
    }

    /// The note editor: enter keeps the note (empty: no note), esc goes
    /// back without changing it.
    fn on_note_key(&mut self, key: KeyEvent, choices: &mut RunChoices) {
        let Some(editor) = self.note.as_mut() else {
            return;
        };
        match editor.on_key(key) {
            NoteOutcome::Stay => {}
            NoteOutcome::Back => self.note = None,
            NoteOutcome::Confirm => {
                let text = editor.text();
                let note = text.trim();
                choices.note = (!note.is_empty()).then(|| note.to_string());
                self.note = None;
            }
        }
    }

    /// Pasted text goes into whatever has the keyboard: the note, the
    /// setting being edited, or the browser's filter.
    pub fn paste(&mut self, text: &str) {
        if let Some(note) = self.note.as_mut() {
            note.insert(text);
        } else if let Some((_, input)) = self.editing.as_mut() {
            input.insert(text);
        } else if self.browsing {
            self.browser.paste(text);
        }
    }

    /// The mouse wheel: moves in the file browser when it is open, and
    /// scrolls the review.
    pub fn scroll(&mut self, delta: isize) {
        if self.browsing {
            self.browser.move_by(delta);
        } else if self.step == Step::Review {
            self.scroll_review(delta);
        }
    }

    /// Scroll the review by `delta` rows (kept in range when drawn).
    fn scroll_review(&mut self, delta: isize) {
        let next = i64::from(self.review_scroll) + delta as i64;
        self.review_scroll = next.clamp(0, i64::from(u16::MAX)) as u16;
    }
}
