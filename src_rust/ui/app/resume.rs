//! Continuing a failed or interrupted run from the UI (`auto resume`).
//!
//! - **History** is read on a background thread when the UI opens (so also
//!   right after a run) and when the Flows tab is shown again a while
//!   later: never per frame, as there can be hundreds of records.
//! - **After a run** launched from the UI, if that run failed or was
//!   interrupted, a dialog offers to continue it.
//! - **On the Flows tab**, the details pane says how the selected flow's
//!   last run went, and `R` opens the same dialog for it.
//! - **The dialog:** `r` / enter resumes (succeeded units are kept, failed
//!   ones run again, told why), `n` adds a note first, `k` rechecks
//!   hand-made fixes without an agent (when there is something to check),
//!   `c` reopens each failed unit's agent conversation (when one was
//!   recorded and the agent can), esc dismisses.

use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::{App, Mode, ToastKind};
use crate::catalog::Catalog;
use crate::exec::report::UnitReport;
use crate::history::{self, RunRecord, Status};
use crate::ui::mouse::key;
use crate::ui::note::{NoteEditor, NoteOutcome};
use crate::ui::{ContinueRun, Launch};

/// History older than this is read again when the Flows tab is shown.
const STALE: Duration = Duration::from_secs(20);
/// Longest reason a headline quotes (the run's record has all of it).
const MAX_REASON: usize = 160;

/// What the UI needs to know about one recorded run (a chain, or a flow
/// run of its own), worked out once when history is read.
#[derive(Debug, Clone, PartialEq)]
pub struct RunSummary {
    pub id: String,
    pub flow: String,
    pub cwd: String,
    pub started_at: u64,
    pub status: Status,
    pub chain: bool,
    /// A run per file (`--each`): its units are files.
    pub each: bool,
    /// Units (links, for a chain) that succeeded, of all of them.
    pub ok: usize,
    pub total: usize,
    /// What a resume keeps and runs again.
    pub kept: usize,
    pub redo: usize,
    /// Why it failed: the first failed unit's reason, or the run's error.
    pub reason: Option<String>,
    /// The run that already continued this one.
    pub resumed_by: Option<String>,
    /// Part of an agent handover (`auto takeover` continues those).
    pub handover: bool,
    /// The process that ran it is still going.
    pub alive: bool,
    /// The run had its own `--check`.
    pub has_check: bool,
    /// The agent the run asked for (`--brand`).
    pub brand: Option<String>,
    /// Agents whose conversation was recorded for a failed unit.
    pub sessions: Vec<String>,
    /// Chains: the link to resume was refused at its handover check.
    pub refused_handover: bool,
    /// What it did and cost, for the Runs tab.
    pub facts: super::runs::RunFacts,
}

impl RunSummary {
    pub fn of(r: &RunRecord) -> RunSummary {
        let chain = r.kind == "chain";
        let alive = r.process_alive();
        // A run still marked running whose process is gone was stopped.
        let status = match r.status.unwrap_or(Status::Running) {
            Status::Running if r.pid.is_some() && !alive => Status::Interrupted,
            s => s,
        };
        let mut s = RunSummary {
            id: r.id.clone(),
            flow: r.flow.clone(),
            cwd: r.cwd.clone(),
            started_at: r.started_at,
            status,
            chain,
            each: r.meta.each,
            ok: 0,
            total: 0,
            kept: 0,
            redo: 0,
            reason: None,
            resumed_by: r.resumed_by.clone(),
            handover: r.tags.iter().any(|t| t.starts_with("handover:")),
            alive,
            has_check: r.meta.check.is_some(),
            brand: r.meta.brand.clone(),
            sessions: Vec::new(),
            refused_handover: false,
            facts: super::runs::RunFacts::of(r),
        };
        if chain {
            s.count_links(r);
        } else {
            s.count_units(r);
        }
        if s.reason.is_none() {
            s.reason = r.error.clone().filter(|e| !e.trim().is_empty());
        }
        s
    }

    fn count_units(&mut self, r: &RunRecord) {
        let units: Vec<UnitReport> = r
            .units
            .iter()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .collect();
        self.ok = units.iter().filter(|u| u.ok).count();
        self.total = r.planned.len().max(r.units_total).max(units.len());
        if self.total == 0 && self.status != Status::Done {
            self.total = 1; // a run that stopped before planning: one unit
        }
        self.kept = self.ok;
        self.redo = self.total.saturating_sub(self.ok);
        let failed: Vec<&UnitReport> = units.iter().filter(|u| !u.ok).collect();
        self.reason = failed
            .first()
            .map(|u| u.reason.clone().unwrap_or_else(|| u.failure()));
        // The conversation of each failed unit's last attempt that has one.
        for u in failed {
            let brand = u
                .attempts
                .iter()
                .rev()
                .find(|a| a.steps.first().is_some_and(|s| s.session.is_some()))
                .map(|a| a.brand.clone());
            if let Some(b) = brand.filter(|b| !self.sessions.contains(b)) {
                self.sessions.push(b);
            }
        }
    }

    fn count_links(&mut self, r: &RunRecord) {
        let n = r.chain.len();
        let at = r.chain.iter().position(|l| l.status != "ok").unwrap_or(n);
        self.total = n;
        self.ok = r.chain.iter().filter(|l| l.status == "ok").count();
        self.kept = at;
        self.redo = n - at;
        if let Some(link) = r.chain.get(at) {
            self.refused_handover = link.status == "broken";
            self.reason = link.problems.first().cloned();
        }
    }

    /// Whether `auto resume` takes it (the same rules as the CLI's).
    pub fn resumable(&self) -> bool {
        matches!(self.status, Status::Error | Status::Interrupted)
            && !self.alive
            && self.resumed_by.is_none()
            && !self.handover
            && self.redo > 0
    }

    /// "failed", "interrupted", "succeeded" or "running".
    pub fn status_word(&self) -> &'static str {
        match self.status {
            Status::Done => "succeeded",
            Status::Error => "failed",
            Status::Interrupted => "interrupted",
            Status::Running => "running",
        }
    }

    /// The run's parts are separate files (`--each`, or several runs).
    pub fn per_file(&self) -> bool {
        !self.chain && (self.each || self.total > 1)
    }

    /// "links" or "files" (or the singular); `None` for a run that is one
    /// run of the flow (it has no parts worth naming).
    pub fn unit_word(&self, n: usize) -> Option<&'static str> {
        match (self.chain, self.per_file(), n) {
            (true, _, 1) => Some("link"),
            (true, _, _) => Some("links"),
            (false, true, 1) => Some("file"),
            (false, true, _) => Some("files"),
            (false, false, _) => None,
        }
    }

    /// "<flow> failed: 2 of 5 files ok — <first reason>", or for one run
    /// "<flow> failed — <reason>".
    pub fn headline(&self) -> String {
        let mut s = format!("{} {}", self.flow, self.status_word());
        if let Some(word) = self.unit_word(self.total) {
            s.push_str(&format!(": {} of {} {word} ok", self.ok, self.total));
        }
        if let Some(why) = &self.reason {
            let why = first_line(why);
            s.push_str(" — ");
            if why.chars().count() > MAX_REASON {
                s.extend(why.chars().take(MAX_REASON - 1));
                s.push('…');
            } else {
                s.push_str(why);
            }
        }
        s
    }

    /// Why `R` can't continue it, in plain words.
    pub fn why_not(&self) -> String {
        let flow = &self.flow;
        if let Some(by) = &self.resumed_by {
            return format!("the last run of {flow} was already continued as {by}");
        }
        match self.status {
            Status::Done => format!("the last run of {flow} succeeded — nothing to continue"),
            Status::Running => format!("the last run of {flow} is still running"),
            _ if self.alive => format!("the last run of {flow} is still running"),
            _ if self.handover => {
                format!(
                    "the last run of {flow} is part of a handover — continue it with auto takeover"
                )
            }
            _ => format!("the last run of {flow} has nothing left to run again"),
        }
    }
}

/// The first line of a (possibly long) reason.
fn first_line(s: &str) -> &str {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
}

/// "just now", "5 min ago", "3 h ago", "2 d ago".
pub fn ago(then_ms: u64, now_ms: u64) -> String {
    let mins = now_ms.saturating_sub(then_ms) / 60_000;
    match mins {
        0 => "just now".into(),
        1..=59 => format!("{mins} min ago"),
        60..=2879 => format!("{} h ago", mins / 60),
        _ => format!("{} d ago", mins / 1440),
    }
}

/// Recorded runs as last read, and a read in progress.
#[derive(Default)]
pub struct RunHistory {
    /// Newest first.
    pub runs: Vec<RunSummary>,
    rx: Option<Receiver<Vec<RunSummary>>>,
    pub(super) loaded: Option<Instant>,
}

impl RunHistory {
    pub fn loading(&self) -> bool {
        self.rx.is_some()
    }

    /// The newest run of `flow`.
    pub fn latest(&self, flow: &str) -> Option<&RunSummary> {
        self.runs.iter().find(|r| r.flow == flow)
    }
}

/// Every resumable kind of run, summarised, newest first.
fn read_history(home: &Path) -> Vec<RunSummary> {
    let runs_dir = history::runs_dir(home);
    history::resumable_runs(home)
        .iter()
        .map(|r| {
            let mut s = RunSummary::of(r);
            // A run in progress keeps its notes in their own file.
            if s.status == Status::Running {
                let notes = super::runs::live_notes(&runs_dir, &s.id);
                if !notes.is_empty() {
                    s.facts.notes = notes;
                }
            }
            s
        })
        .collect()
}

/// A run started from the UI, to look for in history when the UI is back.
#[derive(Debug, Clone)]
pub struct Launched {
    pub flow: String,
    /// The folder the run records as its own.
    pub cwd: String,
    pub at: u64,
}

/// The ways to continue a run, as the dialog offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Resume,
    Recheck,
    Continue,
}

/// The "continue this run" dialog: the run, and which actions apply.
#[derive(Debug, Clone)]
pub struct ResumeOffer {
    pub run: RunSummary,
    /// The flow (or the run's own `--check`) has something to recheck.
    pub can_recheck: bool,
    /// The failed units' agent conversations can be reopened.
    pub can_continue: bool,
}

impl ResumeOffer {
    pub fn new(run: RunSummary, cat: &Catalog, config: &crate::config::Config) -> ResumeOffer {
        let flow = cat.flow(&run.flow);
        let can_recheck = if run.chain {
            run.refused_handover
        } else {
            run.has_check
                || flow.is_some_and(|f| f.check.is_some() || !f.outputs.is_empty() || f.must_edit)
        };
        // The agent a resume starts with, as `auto resume` picks it: by its
        // canonical id (`Claude` is `claude`), to match the recorded agents.
        let first = run
            .brand
            .clone()
            .or_else(|| flow.and_then(|f| f.brand.clone()))
            .unwrap_or_else(|| config.default_brand.clone());
        let first = crate::brands::find(config, &first).map_or(first, |b| b.id().to_string());
        let can_continue = !run.chain
            && crate::brands::session::caps(&first).resume
            && run.sessions.contains(&first);
        ResumeOffer {
            run,
            can_recheck,
            can_continue,
        }
    }

    /// The dialog's buttons: (label, key). Actions that don't apply to
    /// this run are left out, so their keys do nothing.
    pub fn buttons(&self) -> Vec<(&'static str, KeyEvent)> {
        let k = |c: char| key(KeyCode::Char(c));
        let mut out = vec![("Resume  r", k('r')), ("With a note  n", k('n'))];
        if self.can_recheck {
            out.push(("Recheck  k", k('k')));
        }
        if self.can_continue {
            out.push(("Continue conversations  c", k('c')));
        }
        out.push(("Dismiss  esc", key(KeyCode::Esc)));
        out
    }

    /// What a resume keeps and runs again: "2 files kept · 3 to run
    /// again, each told why it stopped", or for one run "Runs it again;
    /// the agent is told why it stopped."
    pub fn plan(&self) -> String {
        let r = &self.run;
        match r.unit_word(r.kept) {
            Some(word) if r.chain => format!(
                "{} {word} kept · resumes at link {} of {}",
                r.kept,
                r.kept + 1,
                r.total
            ),
            Some(word) => format!(
                "{} {word} kept · {} to run again, each told why it stopped",
                r.kept, r.redo
            ),
            None => "Resuming runs it again; the agent is told why it stopped.".into(),
        }
    }

    /// What the button with key `k` does, in one line.
    pub fn about(&self, k: KeyEvent) -> String {
        let r = &self.run;
        match (k.code, r.chain) {
            (KeyCode::Char('r'), true) => format!(
                "Run the chain again from link {}; the links that worked are kept.",
                r.kept + 1
            ),
            (KeyCode::Char('r'), false) => match r.unit_word(r.redo) {
                Some(word) => format!(
                    "Run the {} {word} that didn't finish again; the rest are kept.",
                    r.redo
                ),
                None => "Run it again; the agent is told why it stopped.".into(),
            },
            (KeyCode::Char('n'), _) => {
                "Type an instruction first; it is added to the agent's prompt.".into()
            }
            (KeyCode::Char('k'), true) => {
                "You fixed the handover by hand: check it again without an agent, then go on."
                    .into()
            }
            (KeyCode::Char('k'), false) => {
                "You fixed the files by hand: check them again without running an agent.".into()
            }
            (KeyCode::Char('c'), _) => match r.unit_word(2) {
                Some(word) => format!(
                    "Reopen the agent conversation of each failed {}, so it keeps what it read.",
                    word.trim_end_matches('s')
                ),
                None => "Reopen the agent's own conversation, so it keeps what it read.".into(),
            },
            _ => "Keep it as it is; R on the Flows tab offers this again.".into(),
        }
    }
}

impl App {
    // ----- history ---------------------------------------------------------

    /// Read run history on a background thread.
    pub fn start_history_load(&mut self) {
        let (tx, rx) = mpsc::channel();
        let home = self.ws.home.clone();
        thread::spawn(move || {
            let _ = tx.send(read_history(&home));
        });
        self.history.rx = Some(rx);
    }

    /// Read it again if it is old (when the Flows tab is shown).
    pub(super) fn refresh_history_if_stale(&mut self) {
        let stale = self.history.loaded.is_none_or(|t| t.elapsed() > STALE);
        if stale && !self.history.loading() {
            self.start_history_load();
        }
    }

    /// Called every frame: take finished history, then offer to continue
    /// the run just launched from the UI if it didn't succeed.
    pub(super) fn poll_history(&mut self) {
        let Some(runs) = self.history.rx.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return;
        };
        self.set_history(runs);
    }

    fn set_history(&mut self, runs: Vec<RunSummary>) {
        let selected = self.selected_run().map(|r| r.id.clone());
        self.history.runs = runs;
        self.reselect_run(selected);
        self.history.rx = None;
        self.history.loaded = Some(Instant::now());
        if let Some(l) = self.after_run.take() {
            self.offer_after_run(&l);
        }
    }

    /// Wait for the history read in progress (tests).
    #[cfg(test)]
    pub fn wait_for_history(&mut self) {
        if let Some(rx) = self.history.rx.take() {
            let runs = rx.recv().unwrap_or_default();
            self.set_history(runs);
        }
    }

    /// The run `l` started, if it failed or was interrupted: ask.
    fn offer_after_run(&mut self, l: &Launched) {
        let Some(run) = self
            .history
            .runs
            .iter()
            .find(|r| r.flow == l.flow && r.cwd == l.cwd && r.started_at >= l.at)
            .filter(|r| r.resumable())
            .cloned()
        else {
            return;
        };
        if matches!(self.mode, Mode::Normal) {
            self.open_offer(run);
        } else {
            self.toast(
                format!("{} — R on the Flows tab continues it", run.headline()),
                ToastKind::Error,
            );
        }
    }

    // ----- the dialog ------------------------------------------------------

    pub(super) fn open_offer(&mut self, run: RunSummary) {
        let offer = ResumeOffer::new(run, &self.catalog, &self.ws.config);
        self.mode = Mode::ResumeRun(Box::new(offer));
    }

    /// `R` on the Flows tab: continue the selected flow's last run.
    pub(super) fn offer_selected_run(&mut self) {
        let Some(flow) = self.catalog.flows.get(self.selected()) else {
            if self.selected_broken_flow().is_some() {
                self.toast_broken_flow();
            }
            return;
        };
        let name = flow.name.clone();
        match self.history.latest(&name).cloned() {
            Some(run) if run.resumable() => self.open_offer(run),
            Some(run) => self.toast(run.why_not(), ToastKind::Info),
            None if self.history.loading() => self.toast(
                "reading run history — try again in a moment",
                ToastKind::Info,
            ),
            None => self.toast(
                format!("{name} has no recorded runs yet — enter runs it"),
                ToastKind::Info,
            ),
        }
    }

    /// Keys of the dialog (after the confirm-dialog handling, so only the
    /// keys of buttons it shows arrive here).
    pub(super) fn on_resume_key(&mut self, offer: Box<ResumeOffer>, k: KeyEvent) -> Mode {
        match k.code {
            KeyCode::Char('r') => self.launch_resume(&offer, How::Resume, None),
            KeyCode::Char('n') => return Mode::ResumeNote(offer, NoteEditor::default()),
            KeyCode::Char('k') if offer.can_recheck => {
                self.launch_resume(&offer, How::Recheck, None)
            }
            KeyCode::Char('c') if offer.can_continue => {
                self.launch_resume(&offer, How::Continue, None)
            }
            KeyCode::Esc => self.toast("R on the Flows tab continues it later", ToastKind::Info),
            _ => return Mode::ResumeRun(offer),
        }
        Mode::Normal
    }

    /// The note box: enter resumes with the note, esc goes back.
    pub(super) fn on_resume_note_key(
        &mut self,
        offer: Box<ResumeOffer>,
        mut note: NoteEditor,
        k: KeyEvent,
    ) -> Mode {
        match note.on_key(k) {
            NoteOutcome::Stay => Mode::ResumeNote(offer, note),
            NoteOutcome::Back => Mode::ResumeRun(offer),
            NoteOutcome::Confirm if note.text().trim().is_empty() => {
                self.toast(
                    "type an instruction for the agent, or esc to go back",
                    ToastKind::Error,
                );
                Mode::ResumeNote(offer, note)
            }
            NoteOutcome::Confirm => {
                let text = note.text().trim().to_string();
                self.launch_resume(&offer, How::Resume, Some(text));
                Mode::Normal
            }
        }
    }

    /// Close the UI and continue the run (`auto resume <id> …`).
    fn launch_resume(&mut self, offer: &ResumeOffer, how: How, note: Option<String>) {
        let run = &offer.run;
        self.select_flow(&run.flow);
        self.launched = Some(Launched {
            flow: run.flow.clone(),
            cwd: run.cwd.clone(),
            at: history::now_ms(),
        });
        self.launch = Some(Launch {
            ws: self.ws.clone(),
            flow: run.flow.clone(),
            args: Default::default(),
            resume: None,
            continue_run: Some(ContinueRun {
                id: run.id.clone(),
                note,
                recheck: how == How::Recheck,
                continue_conversation: how == How::Continue,
            }),
        });
        self.quit = true;
    }
}
