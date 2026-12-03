//! The chain builder's place in the app: `c` on the Flows tab opens it
//! (a new chain starting with the selected flow, or the selected saved
//! chain to edit), saving reloads and selects the chain, and "run now"
//! opens the normal Run dialog for the first link with the others to run
//! after it, as `--then` would.
//!
//! The one-off chain rides along with the Run dialog as [`PendingChain`]:
//! when the dialog launches the first flow, [`App::attach_chain_run`] adds
//! the other links to that launch; when the dialog closes without one,
//! the chain is forgotten.

use ratatui::crossterm::event::KeyEvent;

use super::{App, Mode, Tab, ToastKind};
use crate::catalog::{Flow, LinkRef};
use crate::ui::chain_builder::{short_path, ChainBuilder, Ctx, Outcome, RunRequest};

/// A chain to run once (not saved): the Run dialog is open for `first`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingChain {
    pub first: String,
    pub then: Vec<String>,
}

impl PendingChain {
    /// The chain as a flow, for the checks a saved chain gets.
    fn as_flow(&self) -> Flow {
        let mut links = vec![LinkRef::Named(self.first.clone())];
        links.extend(self.then.iter().cloned().map(LinkRef::Named));
        Flow {
            name: self.name(),
            chain: links,
            ..Flow::default()
        }
    }

    /// `a → b → c`, the name a chain run is recorded under.
    pub fn name(&self) -> String {
        crate::chain::arrow(
            std::iter::once(self.first.as_str()).chain(self.then.iter().map(String::as_str)),
        )
    }
}

impl App {
    /// `c` on the Flows tab.
    pub(super) fn open_chain_builder(&mut self) {
        let Some(flow) = self.catalog.flows.get(self.selected()).cloned() else {
            if self.selected_broken_flow().is_some() {
                self.toast_broken_flow();
            }
            return;
        };
        let agents = self.chain_agents();
        let ctx = Ctx {
            ws: &self.ws,
            cat: &self.catalog,
            agents: &agents,
        };
        let builder = if flow.is_chain() {
            ChainBuilder::edit(&ctx, &flow)
        } else {
            Ok(ChainBuilder::start_with(&ctx, &flow.name))
        };
        match builder {
            Ok(b) => self.mode = Mode::ChainBuilder(Box::new(b)),
            Err(e) => self.toast(e, ToastKind::Error),
        }
    }

    /// A key while the chain builder is open.
    pub(super) fn on_chain_key(&mut self, mut b: Box<ChainBuilder>, key: KeyEvent) -> Mode {
        let agents = self.chain_agents();
        let ctx = Ctx {
            ws: &self.ws,
            cat: &self.catalog,
            agents: &agents,
        };
        let outcome = b.on_key(&ctx, key);
        self.after_chain_outcome(b, outcome)
    }

    /// A click on row `idx` of the builder's links.
    pub fn on_chain_click(&mut self, idx: usize) {
        let Mode::ChainBuilder(mut b) = std::mem::replace(&mut self.mode, Mode::Normal) else {
            return;
        };
        let agents = self.chain_agents();
        let ctx = Ctx {
            ws: &self.ws,
            cat: &self.catalog,
            agents: &agents,
        };
        let outcome = b.click(&ctx, idx);
        self.mode = self.after_chain_outcome(b, outcome);
    }

    fn after_chain_outcome(&mut self, b: Box<ChainBuilder>, outcome: Outcome) -> Mode {
        match outcome {
            Outcome::Stay => Mode::ChainBuilder(b),
            Outcome::Close => Mode::Normal,
            Outcome::Saved { name, path } => {
                self.chain_saved(&name, &path);
                Mode::Normal
            }
            Outcome::Run(req) => self.run_chain(req).unwrap_or(Mode::ChainBuilder(b)),
        }
    }

    /// Reload, select the saved chain, and say where it went (or why it
    /// doesn't load, which the file check should make impossible).
    fn chain_saved(&mut self, name: &str, path: &std::path::Path) {
        self.reload();
        self.set_tab(Tab::Flows);
        match self.catalog.flow(name).filter(|f| f.is_chain()) {
            Some(_) => {
                self.select_flow(name);
                self.toast(
                    format!("chain {name} saved to {} · enter runs it", short_path(path)),
                    ToastKind::Success,
                );
            }
            None => {
                self.select_flow_file(path);
                self.toast(
                    format!(
                        "{} was written but doesn't load as a chain",
                        short_path(path)
                    ),
                    ToastKind::Error,
                );
            }
        }
    }

    /// Open the Run dialog for the chain; `None` (with a toast) if its
    /// first flow can't be selected.
    fn run_chain(&mut self, req: RunRequest) -> Option<Mode> {
        let (first, pending) = match req {
            RunRequest::Saved(name) => (name, None),
            RunRequest::OneOff(names) => {
                let (first, then) = names.split_first()?;
                let pending = PendingChain {
                    first: first.clone(),
                    then: then.to_vec(),
                };
                (first.clone(), Some(pending))
            }
        };
        let Some(i) = self.catalog.flows.iter().position(|f| f.name == first) else {
            self.toast(
                format!("{first} isn't in the flow list, so it can't start a chain here"),
                ToastKind::Error,
            );
            return None;
        };
        self.set_tab(Tab::Flows);
        self.lists[Tab::Flows.index()].select(Some(i));
        self.open_run_dialog();
        self.chain_run = pending;
        Some(std::mem::replace(&mut self.mode, Mode::Normal))
    }

    /// After every key: a launch of the one-off chain's first flow gets
    /// the other links (`--then`); once the Run dialog is gone without a
    /// launch, the chain is forgotten.
    pub(super) fn attach_chain_run(&mut self) {
        let Some(pending) = self.chain_run.take() else {
            return;
        };
        let launching = self
            .launch
            .as_ref()
            .is_some_and(|l| l.flow == pending.first && l.continue_run.is_none());
        if !launching {
            if matches!(self.mode, Mode::LaunchFlow(_) | Mode::RunInput(..)) {
                self.chain_run = Some(pending);
            }
            return;
        }
        let given: Vec<String> = self
            .launch
            .as_ref()
            .map(|l| l.args.vars.iter().map(|(k, _)| k.clone()).collect())
            .unwrap_or_default();
        let missing: Vec<String> = crate::chain::required_vars(&pending.as_flow(), &self.catalog)
            .into_iter()
            .filter(|v| !given.contains(v))
            .collect();
        if !missing.is_empty() {
            // Not yet: back to the dialog, with the same files marked.
            self.launch = None;
            self.launched = None;
            self.quit = false;
            self.open_run_dialog();
            self.toast(
                format!(
                    "the chain needs {} — press ctrl+v to set it",
                    missing.join(", ")
                ),
                ToastKind::Error,
            );
            self.chain_run = Some(pending);
            return;
        }
        if let Some(l) = self.launch.as_mut() {
            l.args.then = pending.then.clone();
        }
        // The run is recorded under the chain's name: look for that after.
        if let Some(l) = self.launched.as_mut() {
            l.flow = pending.name();
        }
    }

    /// For the Run dialog: the links that run after its flow, and the
    /// variables they need that aren't set yet.
    pub fn chain_banner(&self) -> Option<(Vec<String>, Vec<String>)> {
        let pending = self.chain_run.as_ref()?;
        let given = &self.run_choices.vars;
        let missing = crate::chain::required_vars(&pending.as_flow(), &self.catalog)
            .into_iter()
            .filter(|v| !given.iter().any(|(k, _)| k == v))
            .collect();
        Some((pending.then.clone(), missing))
    }

    /// Agents a link can be given: the installed ones once the scan is
    /// done, else every agent auto knows.
    fn chain_agents(&self) -> Vec<String> {
        match &self.scan {
            Some(scan) => scan
                .iter()
                .filter(|d| d.found())
                .map(|d| d.id.clone())
                .collect(),
            None => crate::brands::ids(&self.ws.config),
        }
    }
}
