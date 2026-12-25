//! The chain builder: make a chain out of flows you already have, or edit
//! a saved one, without writing JSON.
//!
//! - Add, remove, replace and reorder links; flows are picked from a list
//!   you can filter by typing.
//! - Each link may have its own agent, model, check ("must pass before the
//!   next link") and variables; it may continue the previous link's
//!   conversation (`"session": "continue"`) and hand the next link checked
//!   findings (`"kat"`).
//! - While you build, every link says what it gets from the one before
//!   (predicted by [`crate::chain::preview`]) and what it still needs.
//! - Saving asks for a name and a description, then shows the exact file
//!   it will write; nothing is written before you approve it
//!   (`chain_builder/save.rs`).
//! - "Run now" runs the chain once without saving it (`auto a --then b`).
//!
//! This file holds the state and the keys; `dialogs/chain.rs` draws it and
//! `app/chaining.rs` connects it to the rest of the UI.

mod save;

use std::collections::BTreeMap;
use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::ListState;

use super::text::{parse_vars, Input};
use crate::catalog::flow::LinkSession;
use crate::catalog::{Catalog, Flow, LinkRef, LinkSpec};
use crate::chain::preview::{self, Preview};
use crate::config::Workspace;
use crate::kat::KatSpec;

pub use save::{check_name, short_path, Review};

/// What the builder needs from the app to react to a key.
pub struct Ctx<'a> {
    pub ws: &'a Workspace,
    pub cat: &'a Catalog,
    /// Agents that can be chosen for a link (installed ones first).
    pub agents: &'a [String],
}

/// A saved chain being edited.
#[derive(Debug, Clone)]
pub struct Saved {
    pub name: String,
    pub path: PathBuf,
    /// The file as it was when the builder opened it: every field the
    /// builder doesn't show is kept from here, and a file changed on disk
    /// in the meantime is never overwritten.
    pub raw: String,
    /// The chain's own default files and variable values (for the preview).
    pub files: Vec<String>,
    pub vars: Vec<crate::compose::VarDefault>,
}

/// Which part of the builder has the keyboard.
#[derive(Debug, Clone)]
pub enum Step {
    /// The list of links.
    Links,
    /// Choosing a flow to add (or to put in place of a link).
    Pick(Picker),
    /// Typing one option of the selected link.
    Field(LinkField, Input),
    /// Saving: the name…
    Name(Input),
    /// …a one-line description…
    Describe(Input),
    /// …and the file it will write, for approval.
    Review(Box<Review>),
    /// Close without saving the changes?
    Discard,
}

/// A link option typed as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkField {
    Model,
    Check,
    Vars,
}

/// The flow picker.
#[derive(Debug, Clone, Default)]
pub struct Picker {
    pub filter: String,
    pub state: ListState,
    /// Where the chosen flow goes.
    pub at: usize,
    /// It replaces the link at `at` instead of being inserted there.
    pub replace: bool,
}

/// What a key did, for the app to act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
    /// The chain was written; reload and select it.
    Saved {
        name: String,
        path: PathBuf,
    },
    Run(RunRequest),
}

/// How "run now" runs the chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunRequest {
    /// A one-off chain of these flows (`auto a --then b --then c`).
    OneOff(Vec<String>),
    /// The saved chain, unchanged.
    Saved(String),
}

/// The builder's whole state.
#[derive(Debug, Clone)]
pub struct ChainBuilder {
    pub links: Vec<LinkSpec>,
    /// Selected row: a link, or `links.len()` for "add a flow".
    pub selected: usize,
    pub editing: Option<Saved>,
    pub step: Step,
    pub preview: Preview,
    /// Something changed since the builder opened.
    pub changed: bool,
    /// Name and description chosen while saving.
    pub name: String,
    pub description: String,
    /// One line of feedback: (text, is it an error).
    pub note: Option<(String, bool)>,
}

impl ChainBuilder {
    /// A new chain starting with `first`; the picker opens for link 2.
    pub fn start_with(ctx: &Ctx, first: &str) -> ChainBuilder {
        let mut b = ChainBuilder::with_links(ctx, vec![named(first)], None);
        b.selected = 1;
        b.step = Step::Pick(Picker {
            at: 1,
            ..Picker::default()
        });
        b
    }

    /// Edit the saved chain `flow`. Fails when its file can't be read.
    pub fn edit(ctx: &Ctx, flow: &Flow) -> Result<ChainBuilder, String> {
        let raw = std::fs::read_to_string(&flow.source)
            .map_err(|e| format!("can't read {}: {e}", flow.source.display()))?;
        let saved = Saved {
            name: flow.name.clone(),
            path: flow.source.clone(),
            raw,
            files: flow.files.clone(),
            vars: flow
                .vars
                .iter()
                .filter_map(|v| {
                    v.default.clone().map(|value| crate::compose::VarDefault {
                        name: v.name.clone(),
                        value,
                        path: v.path,
                    })
                })
                .collect(),
        };
        let links = flow.chain.iter().map(LinkRef::spec).collect();
        let mut b = ChainBuilder::with_links(ctx, links, Some(saved));
        b.name = flow.name.clone();
        b.description = flow.description.clone();
        Ok(b)
    }

    fn with_links(ctx: &Ctx, links: Vec<LinkSpec>, editing: Option<Saved>) -> ChainBuilder {
        let mut b = ChainBuilder {
            links,
            selected: 0,
            editing,
            step: Step::Links,
            preview: Preview::default(),
            changed: false,
            name: String::new(),
            description: String::new(),
            note: None,
        };
        b.refresh(ctx);
        b
    }

    /// Predict the handovers again after a change.
    fn refresh(&mut self, ctx: &Ctx) {
        let (files, vars) = match &self.editing {
            Some(s) => (s.files.clone(), s.vars.clone()),
            None => (vec![], vec![]),
        };
        self.preview = preview::preview(ctx.ws, ctx.cat, &self.links, &files, &vars);
    }

    /// Something about the links changed.
    fn changed(&mut self, ctx: &Ctx) {
        self.changed = true;
        self.note = None;
        self.refresh(ctx);
    }

    /// The selected link, if a link (not "add a flow") is selected.
    pub fn link(&self) -> Option<&LinkSpec> {
        self.links.get(self.selected)
    }

    /// Flows the picker offers: every flow that can be a link (not a
    /// chain), matching the filter by name or description.
    pub fn choices<'c>(&self, cat: &'c Catalog) -> Vec<&'c Flow> {
        match &self.step {
            Step::Pick(p) => matching(cat, &p.filter),
            _ => matching(cat, ""),
        }
    }

    /// A click on row `idx` of the links list or the flow picker: select
    /// it, or act on it when it already is (like enter).
    pub fn click(&mut self, ctx: &Ctx, idx: usize) -> Outcome {
        let again = match &mut self.step {
            Step::Links if idx <= self.links.len() => {
                let again = idx == self.selected;
                self.selected = idx;
                again
            }
            Step::Pick(p) => {
                let again = p.state.selected() == Some(idx);
                p.state.select(Some(idx));
                again
            }
            _ => false,
        };
        if again {
            return self.on_key(ctx, plain(KeyCode::Enter));
        }
        Outcome::Stay
    }

    /// Pasted text (bracketed paste) goes into the box being typed in: a
    /// link's model, check or variables, the chain's name or description,
    /// or the flow picker's filter (its first line).
    pub fn paste(&mut self, text: &str) {
        match &mut self.step {
            Step::Field(_, input) | Step::Name(input) | Step::Describe(input) => input.insert(text),
            Step::Pick(p) => {
                let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
                p.filter.push_str(line.trim());
                p.state.select(Some(0));
            }
            Step::Links | Step::Review(_) | Step::Discard => {}
        }
    }

    pub fn on_key(&mut self, ctx: &Ctx, key: KeyEvent) -> Outcome {
        let step = std::mem::replace(&mut self.step, Step::Links);
        match step {
            Step::Links => return self.on_links_key(ctx, key),
            Step::Pick(p) => self.on_pick_key(ctx, p, key),
            Step::Field(f, input) => self.on_field_key(ctx, f, input, key),
            Step::Name(input) => self.on_name_key(ctx, input, key),
            Step::Describe(input) => self.on_describe_key(ctx, input, key),
            Step::Review(r) => return self.on_review_key(r, key),
            Step::Discard => {
                return match key.code {
                    KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => Outcome::Close,
                    _ => Outcome::Stay,
                }
            }
        }
        Outcome::Stay
    }

    fn on_links_key(&mut self, ctx: &Ctx, key: KeyEvent) -> Outcome {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Char('s') if ctrl => self.start_save(),
            KeyCode::Char('r') if ctrl => return self.run_now(),
            KeyCode::Esc if self.changed => self.step = Step::Discard,
            KeyCode::Esc => return Outcome::Close,
            KeyCode::Up if shift => self.move_link(ctx, -1),
            KeyCode::Down if shift => self.move_link(ctx, 1),
            KeyCode::Char('K') => self.move_link(ctx, -1),
            KeyCode::Char('J') => self.move_link(ctx, 1),
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(self.links.len())
            }
            KeyCode::Char('a') | KeyCode::Char('+') | KeyCode::Insert => self.pick(false),
            KeyCode::Enter => self.pick(self.selected < self.links.len()),
            KeyCode::Char('d') | KeyCode::Delete | KeyCode::Backspace => self.remove(ctx),
            KeyCode::Char('b') => self.cycle_agent(ctx),
            KeyCode::Char('m') => self.edit_field(LinkField::Model),
            KeyCode::Char('c') => self.edit_field(LinkField::Check),
            KeyCode::Char('v') => self.edit_field(LinkField::Vars),
            KeyCode::Char('s') => self.toggle_session(ctx),
            KeyCode::Char('f') => self.cycle_findings(ctx),
            _ => {}
        }
        Outcome::Stay
    }

    /// Open the picker: to add after the selected link, or to replace it.
    fn pick(&mut self, replace: bool) {
        let at = if replace {
            self.selected
        } else {
            (self.selected + 1).min(self.links.len())
        };
        self.step = Step::Pick(Picker {
            at,
            replace,
            ..Picker::default()
        });
    }

    fn on_pick_key(&mut self, ctx: &Ctx, mut p: Picker, key: KeyEvent) {
        let choices = matching(ctx.cat, &p.filter);
        let sel = p.state.selected().unwrap_or(0);
        match key.code {
            KeyCode::Esc => return,
            KeyCode::Enter => {
                if let Some(name) = choices.get(sel).map(|f| f.name.clone()) {
                    self.place(ctx, &p, &name);
                }
                return;
            }
            KeyCode::Up => p.state.select(Some(sel.saturating_sub(1))),
            KeyCode::Down => {
                let last = choices.len().saturating_sub(1);
                p.state.select(Some((sel + 1).min(last)))
            }
            KeyCode::Backspace => {
                p.filter.pop();
                p.state.select(Some(0));
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                p.filter.push(c);
                p.state.select(Some(0));
            }
            _ => {}
        }
        self.step = Step::Pick(p);
    }

    /// Put the chosen flow where the picker was opened for.
    fn place(&mut self, ctx: &Ctx, p: &Picker, name: &str) {
        let at = p.at.min(self.links.len());
        if p.replace && at < self.links.len() {
            // A new flow keeps the link's options; they're the user's.
            self.links[at].flow = name.to_string();
        } else {
            self.links.insert(at, named(name));
        }
        self.selected = at;
        self.changed(ctx);
    }

    fn remove(&mut self, ctx: &Ctx) {
        if self.selected < self.links.len() {
            self.links.remove(self.selected);
            self.selected = self.selected.min(self.links.len());
            self.changed(ctx);
        }
    }

    fn move_link(&mut self, ctx: &Ctx, delta: isize) {
        let i = self.selected;
        let j = i as isize + delta;
        if i >= self.links.len() || j < 0 || j as usize >= self.links.len() {
            return;
        }
        self.links.swap(i, j as usize);
        self.selected = j as usize;
        self.changed(ctx);
    }

    /// The selected link's agent: the flow's / default → each agent → back.
    fn cycle_agent(&mut self, ctx: &Ctx) {
        let Some(link) = self.links.get_mut(self.selected) else {
            return;
        };
        link.brand = match &link.brand {
            None => ctx.agents.first().cloned(),
            Some(cur) => ctx
                .agents
                .iter()
                .position(|a| a == cur)
                .and_then(|i| ctx.agents.get(i + 1))
                .cloned(),
        };
        self.changed(ctx);
    }

    /// The selected link: continue the previous link's conversation, or
    /// start a new one (the default). The first link has none to continue.
    fn toggle_session(&mut self, ctx: &Ctx) {
        if self.selected == 0 && !self.links.is_empty() {
            self.note = Some((
                "link 1 has no conversation before it to continue".into(),
                true,
            ));
            return;
        }
        let Some(link) = self.links.get_mut(self.selected) else {
            return;
        };
        link.session = match link.session {
            Some(LinkSession::Continue) => None,
            _ => Some(LinkSession::Continue),
        };
        self.changed(ctx);
    }

    /// The selected link's findings for the next link (KAT): the flow's
    /// own setting → on → off → back.
    fn cycle_findings(&mut self, ctx: &Ctx) {
        let Some(link) = self.links.get_mut(self.selected) else {
            return;
        };
        link.kat = match &link.kat {
            None => Some(KatSpec::On(true)),
            Some(k) if k.enabled() => Some(KatSpec::On(false)),
            Some(_) => None,
        };
        self.changed(ctx);
    }

    fn edit_field(&mut self, field: LinkField) {
        let Some(link) = self.link() else {
            return;
        };
        let text = match field {
            LinkField::Model => link.model.clone().unwrap_or_default(),
            LinkField::Check => link.check.clone().unwrap_or_default(),
            LinkField::Vars => vars_text(&link.vars),
        };
        self.step = Step::Field(field, Input::new(&text));
    }

    fn on_field_key(&mut self, ctx: &Ctx, field: LinkField, mut input: Input, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {}
            KeyCode::Enter => {
                if let Some(link) = self.links.get_mut(self.selected) {
                    let text = input.value.trim();
                    let value = (!text.is_empty()).then(|| text.to_string());
                    match field {
                        LinkField::Model => link.model = value,
                        LinkField::Check => link.check = value,
                        LinkField::Vars => link.vars = parse_vars(text).into_iter().collect(),
                    }
                    self.changed(ctx);
                }
            }
            _ => {
                input.edit(key);
                self.step = Step::Field(field, input);
            }
        }
    }

    /// "Run now": the chain as it stands, once, without saving it.
    fn run_now(&mut self) -> Outcome {
        if let Some(why) = self.preview.blocking.first() {
            self.note = Some((why.clone(), true));
            return Outcome::Stay;
        }
        if let Some(saved) = &self.editing {
            if !self.changed {
                return Outcome::Run(RunRequest::Saved(saved.name.clone()));
            }
            self.note = Some((
                "save your changes first (ctrl+s) to run them, or esc to drop them".into(),
                true,
            ));
            return Outcome::Stay;
        }
        if let Some((i, what)) = self
            .links
            .iter()
            .enumerate()
            .find_map(|(i, l)| own_options(l).map(|w| (i, w)))
        {
            self.note = Some((
                format!(
                    "link {} has its own {what}, which a one-off run can't keep: save the chain (ctrl+s), then run it from the list",
                    i + 1
                ),
                true,
            ));
            return Outcome::Stay;
        }
        Outcome::Run(RunRequest::OneOff(
            self.links.iter().map(|l| l.flow.clone()).collect(),
        ))
    }

    /// ctrl+s: ask for a name (then a description, then approval).
    fn start_save(&mut self) {
        if let Some(why) = self.preview.blocking.first() {
            self.note = Some((why.clone(), true));
            return;
        }
        let name = if self.name.is_empty() {
            suggested_name(&self.links)
        } else {
            self.name.clone()
        };
        self.step = Step::Name(Input::new(&name));
    }

    fn on_name_key(&mut self, ctx: &Ctx, mut input: Input, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.note = None,
            KeyCode::Enter => {
                let name = input.value.trim().to_string();
                match check_name(&name, ctx.cat, self.editing.as_ref()) {
                    Ok(()) => {
                        self.name = name;
                        self.note = None;
                        let text = if self.description.is_empty() {
                            suggested_description(&self.links)
                        } else {
                            self.description.clone()
                        };
                        self.step = Step::Describe(Input::new(&text));
                    }
                    Err(e) => {
                        self.note = Some((e, true));
                        self.step = Step::Name(input);
                    }
                }
            }
            _ => {
                input.edit(key);
                self.step = Step::Name(input);
            }
        }
    }

    fn on_describe_key(&mut self, ctx: &Ctx, mut input: Input, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.step = Step::Name(Input::new(&self.name)),
            KeyCode::Enter => {
                self.description = input.value.trim().to_string();
                match Review::new(ctx.ws, self) {
                    Ok(r) => self.step = Step::Review(Box::new(r)),
                    Err(e) => {
                        self.note = Some((e, true));
                        self.step = Step::Describe(input);
                    }
                }
            }
            _ => {
                input.edit(key);
                self.step = Step::Describe(input);
            }
        }
    }

    fn on_review_key(&mut self, mut r: Box<Review>, key: KeyEvent) -> Outcome {
        match key.code {
            KeyCode::Esc => {
                self.step = Step::Describe(Input::new(&self.description));
                return Outcome::Stay;
            }
            KeyCode::Enter | KeyCode::Char('y') => match r.write(self.editing.as_ref()) {
                Ok(()) => {
                    return Outcome::Saved {
                        name: self.name.clone(),
                        path: r.path.clone(),
                    }
                }
                Err(e) => r.error = Some(e),
            },
            KeyCode::Down | KeyCode::Char('j') => r.scroll = r.scroll.saturating_add(1),
            KeyCode::Up | KeyCode::Char('k') => r.scroll = r.scroll.saturating_sub(1),
            KeyCode::PageDown => r.scroll = r.scroll.saturating_add(10),
            KeyCode::PageUp => r.scroll = r.scroll.saturating_sub(10),
            _ => {}
        }
        self.step = Step::Review(r);
        Outcome::Stay
    }
}

/// Flows that can be links (not chains) whose name or description
/// contains `filter`, ignoring case.
fn matching<'c>(cat: &'c Catalog, filter: &str) -> Vec<&'c Flow> {
    let filter = filter.to_lowercase();
    cat.flows
        .iter()
        .filter(|f| !f.is_chain())
        .filter(|f| {
            filter.is_empty()
                || f.name.to_lowercase().contains(&filter)
                || f.description.to_lowercase().contains(&filter)
        })
        .collect()
}

/// A link with no options of its own.
fn named(flow: &str) -> LinkSpec {
    LinkSpec {
        flow: flow.to_string(),
        ..LinkSpec::default()
    }
}

fn plain(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

/// The options a link sets itself, in words (`None`: it sets none).
pub fn own_options(link: &LinkSpec) -> Option<String> {
    let mut what = Vec::new();
    if link.brand.is_some() {
        what.push("agent");
    }
    if link.model.is_some() {
        what.push("model");
    }
    if link.check.is_some() {
        what.push("check");
    }
    if !link.vars.is_empty() {
        what.push("variables");
    }
    if !link.dirs.is_empty() {
        what.push("folders");
    }
    if link.kat.is_some() {
        what.push("findings (kat)");
    }
    if link.session.is_some() {
        what.push("conversation (session)");
    }
    (!what.is_empty()).then(|| what.join(", "))
}

/// `key=value …` as typed in the Variables box (quoted when needed).
pub fn vars_text(vars: &BTreeMap<String, String>) -> String {
    vars.iter()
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

/// `draft_then_publish`, from the first and last link.
fn suggested_name(links: &[LinkSpec]) -> String {
    match (links.first(), links.last()) {
        (Some(a), Some(b)) => {
            let name = format!("{}_then_{}", a.flow, b.flow);
            if crate::authoring::valid_name(&name) {
                name
            } else {
                String::new()
            }
        }
        _ => String::new(),
    }
}

/// `draft_report, then polish_docs, then publish`.
fn suggested_description(links: &[LinkSpec]) -> String {
    links
        .iter()
        .map(|l| l.flow.as_str())
        .collect::<Vec<_>>()
        .join(", then ")
}
