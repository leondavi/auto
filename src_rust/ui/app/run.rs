//! Running a flow from the UI: the choices the Run wizard makes (kept per
//! flow), its place in the app, the check before a run
//! (`ui::preflight`), and handing the run to the CLI path.
//!
//! The UI only steps aside for a run that can start: one that can't (a
//! missing target, variable or agent) keeps the wizard open, on the step
//! that fixes it, and says why.

use std::path::PathBuf;

use ratatui::crossterm::event::KeyEvent;

use super::{chaining, resume, App, Mode};
use crate::catalog::flow::VarDecl;
use crate::catalog::{Catalog, Flow, LinkRef};
use crate::cli::FlowArgs;
use crate::config::Autonomy;
use crate::ui::browser::FileBrowser;
use crate::ui::preflight::{self, Refusal};
use crate::ui::wizard::{Action, Ctx, RunWizard, Target};
use crate::ui::Launch;

/// Options chosen in the Run wizard; remembered between runs.
#[derive(Debug, Clone)]
pub struct RunChoices {
    /// Agent for this run (`None` = the flow's / default agent).
    pub brand: Option<String>,
    /// One run per marked file instead of one run for all.
    pub each: bool,
    /// With `each`: give each agent up to this many files (`--batch`).
    pub batch: Option<u32>,
    /// Parallel runs when `each` is on.
    pub jobs: usize,
    /// `--tag` labels (kept from flow to flow, like the agent).
    pub tags: Vec<String>,
    /// The flow the choices below were made for: they are cleared when
    /// the wizard opens for another flow.
    pub flow: String,
    /// What the run works on (step 1 of the wizard).
    pub target: Target,
    /// `--var` values.
    pub vars: Vec<(String, String)>,
    /// `--autonomy` (`None` = the flow's / configured autonomy).
    pub autonomy: Option<Autonomy>,
    /// `--max-cost` in US dollars (`None` = the flow's cap, if any).
    pub max_cost: Option<f64>,
    /// `--note`: an instruction added to every prompt of the run.
    pub note: Option<String>,
    /// `--model` (`None` = the flow's / the agent's configured model).
    pub model: Option<String>,
    /// `--retries` (`None` = the flow's, if any).
    pub retries: Option<u32>,
    /// `--fallback`: agents to try, in order, when the main one fails.
    pub fallback: Vec<String>,
    /// `--timeout` in seconds, per agent step.
    pub timeout: Option<u64>,
    /// `--check`: a command that must pass afterwards.
    pub check: Option<String>,
    /// `--dir` and `--read-dir`: extra folders the agent may use (or only
    /// read).
    pub dirs: Vec<String>,
    pub read_dirs: Vec<String>,
    /// The Settings step shows its less common options too.
    pub more: bool,
    /// `--then`: flows to run after this one, as a chain made on the spot
    /// (the chain builder's "run now"); used once.
    pub then: Vec<String>,
    /// Files marked last time, marked again when the wizard reopens (so a
    /// dry run can be followed by the real run on the same files).
    pub targets: Vec<PathBuf>,
}

impl Default for RunChoices {
    fn default() -> Self {
        RunChoices {
            brand: None,
            each: false,
            batch: None,
            jobs: 1,
            tags: Vec::new(),
            flow: String::new(),
            target: Target::Unset,
            vars: Vec::new(),
            autonomy: None,
            max_cost: None,
            note: None,
            model: None,
            retries: None,
            fallback: Vec::new(),
            timeout: None,
            check: None,
            dirs: Vec::new(),
            read_dirs: Vec::new(),
            more: false,
            then: Vec::new(),
            targets: Vec::new(),
        }
    }
}

impl RunChoices {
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
            each: self.each && self.batch.is_none(),
            batch: self.batch.filter(|_| self.each),
            jobs: Some(if self.each { self.jobs } else { 1 }),
            model: self.model.clone(),
            retries: self.retries,
            fallback: self.fallback.clone(),
            timeout: self.timeout,
            check: self.check.clone(),
            dirs: self.dirs.clone(),
            read_dirs: self.read_dirs.clone(),
            ..FlowArgs::default()
        }
    }

    /// Any of the less common options (shown under "More options") is set.
    pub fn has_more(&self) -> bool {
        self.retries.is_some()
            || !self.fallback.is_empty()
            || self.timeout.is_some()
            || self.check.is_some()
            || !self.dirs.is_empty()
            || !self.read_dirs.is_empty()
    }

    /// Forget what belonged to another flow. Returns whether choices made
    /// for this flow before are kept.
    fn start_for(&mut self, flow: &str) -> bool {
        if self.flow == flow {
            return self.target != Target::Unset;
        }
        self.flow = flow.to_string();
        self.target = Target::Unset;
        self.vars.clear();
        self.autonomy = None;
        self.max_cost = None;
        self.note = None;
        self.model = None;
        self.retries = None;
        self.fallback.clear();
        self.timeout = None;
        self.check = None;
        self.dirs.clear();
        self.read_dirs.clear();
        self.then.clear();
        self.targets.clear();
        false
    }
}

impl App {
    /// Open the Run wizard for the selected flow.
    pub(super) fn open_run_wizard(&mut self) {
        let Some(flow) = self.catalog.flows.get(self.selected()) else {
            if self.selected_broken_flow().is_some() {
                self.toast_broken_flow();
            }
            return;
        };
        // Targets, variables, autonomy, cost cap and note belong to one
        // flow; start fresh for another.
        let name = flow.name.clone();
        let remembered = self.run_choices.start_for(&name);
        let Some(ctx) = self.wizard_ctx() else {
            return;
        };
        let wizard = RunWizard::new(self.file_browser(), &ctx, &mut self.run_choices, remembered);
        self.mode = Mode::RunWizard(Box::new(wizard));
    }

    /// The browser behind "Choose files or folders…": where it was last,
    /// with the files marked last time (if still there).
    fn file_browser(&self) -> FileBrowser {
        let dir = self
            .browser_dir
            .clone()
            .filter(|d| d.is_dir())
            .unwrap_or_else(|| self.start_dir.clone());
        let mut browser = FileBrowser::new(dir, self.start_dir.clone());
        browser.marked = self
            .run_choices
            .targets
            .iter()
            .filter(|p| p.exists())
            .cloned()
            .collect();
        browser
    }

    /// What the wizard needs to know about the selected flow (and the
    /// flows run after it, for a chain made on the spot).
    pub fn wizard_ctx(&self) -> Option<Ctx> {
        let cat = &self.catalog;
        let flow = cat.flows.get(self.selected())?.clone();
        let then = &self.run_choices.then;
        let (vars, links) = if then.is_empty() {
            let links: Vec<String> = flow.chain.iter().map(|l| l.flow().to_string()).collect();
            (run_vars(cat, &flow), links)
        } else {
            let chain = chaining::one_off(&flow.name, then);
            let links = chain.chain.iter().map(|l| l.flow().to_string()).collect();
            (run_vars(cat, &chain), links)
        };
        Some(Ctx {
            needs_target: preflight::needs_target(cat, &flow),
            own_files: own_files(cat, &flow),
            agents: self.chain_agents(),
            default_brand: self.ws.config.default_brand.clone(),
            models: self
                .ws
                .config
                .brands
                .iter()
                .filter_map(|(id, s)| s.model.clone().map(|m| (id.clone(), m)))
                .collect(),
            default_autonomy: self.ws.config.autonomy,
            start_dir: self.start_dir.clone(),
            can_batch: links.is_empty()
                && matches!(crate::exec::batch_refusal(cat, &flow), Ok(None)),
            vars,
            links,
            flow,
        })
    }

    /// A key while the wizard is open.
    pub(super) fn on_wizard_key(&mut self, mut wizard: Box<RunWizard>, key: KeyEvent) -> Mode {
        let Some(ctx) = self.wizard_ctx() else {
            return Mode::Normal;
        };
        let action = wizard.on_key(key, &ctx, &mut self.run_choices);
        self.after_wizard(wizard, &ctx, action)
    }

    /// A click on row `idx` of the wizard (a choice, a setting, or a file
    /// in its browser).
    pub fn on_wizard_click(&mut self, idx: usize) {
        let Mode::RunWizard(mut wizard) = std::mem::replace(&mut self.mode, Mode::Normal) else {
            return;
        };
        let Some(ctx) = self.wizard_ctx() else {
            return;
        };
        let action = wizard.click(idx, &ctx, &mut self.run_choices);
        self.mode = self.after_wizard(wizard, &ctx, action);
    }

    fn after_wizard(&mut self, wizard: Box<RunWizard>, ctx: &Ctx, action: Action) -> Mode {
        match action {
            Action::Stay => Mode::RunWizard(wizard),
            Action::Cancel => {
                self.keep_marks(&wizard);
                // A chain made on the spot is for this one run only.
                self.run_choices.then.clear();
                Mode::Normal
            }
            Action::Run { dry_run } => self.run_from_wizard(wizard, ctx, dry_run),
        }
    }

    /// Run (or dry-run) with the wizard's choices; when something is
    /// missing, stay and show the step that needs attention.
    fn run_from_wizard(&mut self, mut wizard: Box<RunWizard>, ctx: &Ctx, dry_run: bool) -> Mode {
        if let Some(step) =
            wizard.first_missing(crate::ui::wizard::Step::Review, ctx, &self.run_choices)
        {
            wizard.reached = wizard.reached.max(step);
            wizard.show_missing(step, ctx, &self.run_choices);
            return Mode::RunWizard(wizard);
        }
        let targets = wizard.targets(ctx, &self.run_choices);
        self.keep_marks(&wizard);
        match self.launch_selected(&targets, dry_run) {
            None => Mode::Normal,
            Some(refusal) => {
                wizard.refused(&refusal, ctx, &self.run_choices);
                Mode::RunWizard(wizard)
            }
        }
    }

    /// Remember the browser's folder and marks for the next time.
    fn keep_marks(&mut self, wizard: &RunWizard) {
        self.browser_dir = Some(wizard.browser.dir.clone());
        self.run_choices.targets = wizard.browser.marked.clone();
    }

    /// Why the selected flow can't start on these targets, if it can't.
    pub fn run_refusal(&mut self, targets: &[PathBuf]) -> Option<Refusal> {
        self.run_check(targets)?.err()
    }

    /// The check before a run, on these targets: the warnings composing
    /// it gave, or why it can't start. Composing reads files, so the
    /// answer is kept until a choice changes.
    pub fn run_check(&mut self, targets: &[PathBuf]) -> Option<Result<Vec<String>, Refusal>> {
        let flow = self.catalog.flows.get(self.selected())?;
        let args = self.run_choices.args(targets, false);
        let key = format!("{}\n{args:?}", flow.name);
        if let Some((k, result)) = &self.run_check {
            if *k == key {
                return Some(result.clone());
            }
        }
        let result = preflight::check(&self.ws, &self.catalog, flow, &args);
        self.run_check = Some((key, result.clone()));
        Some(result)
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

/// The files a run of `flow` works on when none are given: its own
/// `files`, or (a chain) its first link's.
fn own_files(cat: &Catalog, flow: &Flow) -> Vec<String> {
    if !flow.files.is_empty() {
        return flow.files.clone();
    }
    flow.chain
        .first()
        .and_then(|l| cat.flow(l.flow()))
        .map(|f| f.files.clone())
        .unwrap_or_default()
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
