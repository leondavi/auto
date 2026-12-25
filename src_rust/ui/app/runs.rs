//! The Runs tab: every recorded run (flows and chains, newest first), what
//! each one did and cost, and what can be done with it now.
//!
//! - **What a run did:** its units (files) or links, why the failed ones
//!   failed, a failed check's saved output (`e` opens it), refused tool
//!   calls, the cost (marked partial when an agent reports none), its live
//!   notes. Worked out with the history read (`app/resume.rs`), never per
//!   frame.
//! - **Continue it:** `enter` / `R` on a run that failed or was
//!   interrupted opens the same dialog as on the Flows tab.
//! - **Live notes:** `n` on a run in progress writes a note for its agent
//!   (`auto note`), soft, `now` or `hard` (tab switches; hard asks first,
//!   with what it costs).
//! - History is read again when the tab is shown, every few seconds while
//!   a run is going, and on `r`.
//! - **Timers:** `t` switches the list to timers (`app/timers.rs`).

use std::path::Path;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::{App, Mode, Tab, ToastKind};
use crate::exec::report::{self, UnitReport};
use crate::history::{RunRecord, Status};
use crate::notes::command::NoteOptions;
use crate::notes::Level;
use crate::ui::note::{NoteEditor, NoteOutcome};

/// The Runs tab reads history again when shown after this long…
const STALE: Duration = Duration::from_secs(5);
/// …and this often while one of its runs is going.
const LIVE: Duration = Duration::from_secs(3);
/// Runs the tab lists (the newest).
pub const MAX_RUNS: usize = 300;

/// What a recorded run did, for the Runs tab's details.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunFacts {
    /// `cli`, `ui` or `ci`.
    pub source: String,
    pub finished_at: Option<u64>,
    pub updated_at: u64,
    pub model: Option<String>,
    pub tags: Vec<String>,
    /// Tokens and cache in words (empty: none reported).
    pub usage: String,
    pub cost: Option<f64>,
    /// Agents whose steps reported no cost: the cost leaves them out.
    pub uncosted: Vec<String>,
    /// Tool calls refused for want of an approval, and in how many units.
    pub refused: usize,
    pub refused_units: usize,
    /// A flow run's units (files), in order.
    pub units: Vec<UnitFacts>,
    /// A chain's links, in order.
    pub links: Vec<LinkFacts>,
    /// Notes added while it ran (`auto note`).
    pub notes: Vec<NoteFacts>,
    /// Units running now (their labels).
    pub current: Vec<String>,
    pub resumed_from: Option<String>,
}

/// One unit of a flow run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UnitFacts {
    /// Its files, as given.
    pub label: String,
    pub ok: bool,
    /// Kept from the run a resume continued.
    pub reused: bool,
    pub brand: Option<String>,
    pub duration_ms: u64,
    /// Why it failed, in short.
    pub reason: Option<String>,
    pub refused: usize,
    /// Its failed check, when that is why it failed.
    pub check: Option<CheckFacts>,
}

/// A failed check of a unit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckFacts {
    pub command: String,
    /// "84 KB in 2,100 lines", when its output was too long to keep whole.
    pub size: Option<String>,
    /// The first line that reports a failure (`line N: …`).
    pub first_failure: Option<String>,
    /// Where its whole output was saved (`.auto-logs/…`).
    pub log: Option<String>,
}

/// One link of a chain run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkFacts {
    pub flow: String,
    /// `ok`, `failed`, `broken`, `running`, `pending` or `skipped`.
    pub status: String,
    pub problem: Option<String>,
    pub continued: bool,
}

/// One live note.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoteFacts {
    pub id: u32,
    pub level: &'static str,
    pub status: &'static str,
    pub text: String,
}

impl RunFacts {
    pub fn of(r: &RunRecord) -> RunFacts {
        let mut f = RunFacts {
            source: r.source.clone(),
            finished_at: r.finished_at,
            updated_at: r.updated_at,
            model: r.meta.model.clone(),
            tags: r.tags.clone(),
            // Tokens and cache; the cost has a line of its own.
            usage: report::usage_text(&crate::usage::Usage {
                cost_usd: None,
                ..r.usage
            }),
            cost: r.usage.cost_usd,
            current: r.current.iter().map(|l| l.label.clone()).collect(),
            resumed_from: r.resumed_from.clone(),
            notes: r.live_notes.iter().map(NoteFacts::of).collect(),
            ..RunFacts::default()
        };
        let units: Vec<UnitReport> = r
            .units
            .iter()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .collect();
        // Only the units this run paid for say what it cost.
        f.uncosted = report::uncosted(&units);
        if f.cost.is_none() {
            f.uncosted.clear();
        }
        let refused: Vec<usize> = units
            .iter()
            .filter(|u| !u.reused)
            .map(|u| u.denied().len())
            .filter(|n| *n > 0)
            .collect();
        f.refused = refused.iter().sum();
        f.refused_units = refused.len();
        f.units = units.iter().map(UnitFacts::of).collect();
        f.links = r
            .chain
            .iter()
            .map(|l| LinkFacts {
                flow: l.flow.clone(),
                status: l.status.clone(),
                problem: l.problems.first().cloned(),
                continued: l.continued,
            })
            .collect();
        f
    }

    /// "$0.4210", "$0.42 (partial: copilot reports no cost)", or `None`
    /// when no agent reported a cost.
    pub fn cost_text(&self) -> Option<String> {
        let cost = self.cost?;
        Some(format!(
            "${cost:.4}{}",
            report::partial_text(&self.uncosted)
        ))
    }

    /// The first failed check that saved its whole output.
    pub fn check_log(&self) -> Option<&str> {
        self.units
            .iter()
            .filter_map(|u| u.check.as_ref())
            .find_map(|c| c.log.as_deref())
    }
}

impl UnitFacts {
    fn of(u: &UnitReport) -> UnitFacts {
        let check = (!u.ok)
            .then(|| u.decisive_attempt())
            .flatten()
            .and_then(|a| a.check.as_ref())
            .filter(|c| !c.ok)
            .map(|c| CheckFacts {
                command: c.command.clone(),
                size: c.size.map(|s| s.text()),
                first_failure: c.first_failure.clone(),
                log: c.log.clone(),
            });
        UnitFacts {
            label: match u.targets.as_slice() {
                [] => "the run".to_string(),
                [one] => short(one),
                [first, rest @ ..] => format!("{} +{}", short(first), rest.len()),
            },
            ok: u.ok,
            reused: u.reused,
            brand: u.brand.clone(),
            duration_ms: u.duration_ms,
            reason: (!u.ok).then(|| u.reason.clone().unwrap_or_else(|| u.failure())),
            refused: u.denied().len(),
            check,
        }
    }
}

impl NoteFacts {
    fn of(n: &crate::notes::Note) -> NoteFacts {
        NoteFacts {
            id: n.id,
            level: n.level.label(),
            status: n.status.label(),
            text: n.text.clone(),
        }
    }
}

/// A file's name (and its folder when it has one), as a unit's label.
fn short(path: &str) -> String {
    let p = Path::new(path);
    match (p.parent().and_then(|d| d.file_name()), p.file_name()) {
        (Some(dir), Some(name)) => format!("{}/{}", dir.to_string_lossy(), name.to_string_lossy()),
        (None, Some(name)) => name.to_string_lossy().into_owned(),
        _ => path.to_string(),
    }
}

/// A run in progress's notes, from its notes file (they are copied into
/// the record only when it ends).
pub fn live_notes(runs_dir: &Path, id: &str) -> Vec<NoteFacts> {
    crate::notes::store::Store::new(runs_dir, id)
        .and_then(|s| s.read())
        .map(|f| f.notes.iter().map(NoteFacts::of).collect())
        .unwrap_or_default()
}

/// A note being written for a run in progress (`auto note`).
#[derive(Debug, Clone)]
pub struct LiveNote {
    pub run: super::resume::RunSummary,
    pub level: Level,
    pub editor: NoteEditor,
}

impl LiveNote {
    /// What the level does, in a sentence.
    pub fn about(&self) -> &'static str {
        match self.level {
            Level::Soft => "The agent gets it after its next tool call (Claude Code), or at the next natural pause. It is never stopped.",
            Level::Now => "The agent's next tool call is refused, with your note as the reason, so it changes course at once (Claude Code).",
            Level::Hard => "auto stops the agent and continues the same conversation with your note. The conversation is sent again, so it costs more.",
        }
    }
}

impl App {
    /// The runs the Runs tab lists, newest first: all of them, or with
    /// `h` only those started in the folder the UI was opened in (or one
    /// inside it), as `auto runs --here` lists them.
    pub fn listed_runs(&self) -> impl Iterator<Item = &super::resume::RunSummary> {
        let here = self
            .runs_here
            .then(|| crate::history::pick::Here::at(self.start_dir.clone()));
        self.history
            .runs
            .iter()
            .filter(move |r| here.as_ref().is_none_or(|h| h.holds(&r.cwd)))
            .take(MAX_RUNS)
    }

    /// The run selected on the Runs tab.
    pub fn selected_run(&self) -> Option<&super::resume::RunSummary> {
        if self.timers.shown {
            return None;
        }
        let i = self.lists[Tab::Runs.index()].selected()?;
        self.listed_runs().nth(i)
    }

    /// `h`: only the runs started here ⇄ every folder's.
    fn toggle_runs_here(&mut self) {
        let selected = self.selected_run().map(|r| r.id.clone());
        self.runs_here = !self.runs_here;
        self.reselect_run(selected);
        self.preview_scroll = 0;
        let msg = if self.runs_here {
            format!(
                "only runs started in {} · h shows every folder's",
                crate::ui::browser::pretty_path(&self.start_dir)
            )
        } else {
            "runs from every folder · h shows only this folder's".to_string()
        };
        self.toast(msg, ToastKind::Info);
    }

    /// Read history again when the Runs tab shows old news: shown after a
    /// while, or a run on it is going.
    pub(super) fn refresh_runs_if_due(&mut self, shown: bool) {
        if self.history.loading() {
            return;
        }
        let age = self.history.loaded.map(|t| t.elapsed());
        let live = self
            .history
            .runs
            .iter()
            .take(MAX_RUNS)
            .any(|r| r.status == Status::Running);
        let due = match age {
            None => true,
            Some(a) => (shown && a > STALE) || (live && a > LIVE),
        };
        if due {
            self.start_history_load();
        }
    }

    /// Keys of the Runs tab; true when used.
    pub(super) fn on_runs_key(&mut self, key: KeyEvent) -> bool {
        if self.timers.shown {
            return self.on_timers_key(key);
        }
        match key.code {
            KeyCode::Char('t') => self.toggle_timers(),
            KeyCode::Enter | KeyCode::Char('R') => self.continue_selected_run(),
            KeyCode::Char('n') => self.open_live_note(),
            KeyCode::Char('e') => self.open_check_log(),
            KeyCode::Char('h') => self.toggle_runs_here(),
            KeyCode::Char('r') => {
                if !self.history.loading() {
                    self.start_history_load();
                }
                self.toast("reading run history…", ToastKind::Info);
            }
            _ => return false,
        }
        true
    }

    /// `enter` / `R`: continue the selected run, or say why it can't be.
    fn continue_selected_run(&mut self) {
        match self.selected_run().cloned() {
            Some(run) if run.resumable() => self.open_offer(run),
            Some(run) if run.status == Status::Running => self.toast(
                "this run is still going: n adds a note for its agent",
                ToastKind::Info,
            ),
            Some(run) => self.toast(run.why_not(), ToastKind::Info),
            None => {}
        }
    }

    /// `n`: a note for the selected run's agent, if it is still going.
    fn open_live_note(&mut self) {
        let Some(run) = self.selected_run().cloned() else {
            return;
        };
        if run.status != Status::Running {
            let how = if run.resumable() {
                " — enter continues it, with a note if you like"
            } else {
                ""
            };
            self.toast(
                format!(
                    "notes are for runs in progress: this one {}{how}",
                    run.status_word()
                ),
                ToastKind::Info,
            );
            return;
        }
        let editor = self.take_note_draft(&run.id);
        self.mode = Mode::LiveNote(Box::new(LiveNote {
            run,
            level: Level::Soft,
            editor,
        }));
    }

    /// `e`: open the selected run's saved check output in the editor.
    fn open_check_log(&mut self) {
        let log = self
            .selected_run()
            .and_then(|r| r.facts.check_log().map(str::to_string));
        match log {
            Some(path) if Path::new(&path).is_file() => self.pending_edit = Some(path.into()),
            Some(_) => self.toast(
                "that check output is gone (a later attempt passed, or it was cleaned up)",
                ToastKind::Info,
            ),
            None => self.toast("this run has no saved check output", ToastKind::Info),
        }
    }

    /// Keys while writing a live note: tab switches the level, enter adds
    /// it (a hard one asks first), esc goes back.
    pub(super) fn on_live_note_key(&mut self, mut note: Box<LiveNote>, key: KeyEvent) -> Mode {
        if matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
            note.level = next_level(note.level, key.code == KeyCode::BackTab);
            return Mode::LiveNote(note);
        }
        match note.editor.on_key(key) {
            NoteOutcome::Stay => Mode::LiveNote(note),
            NoteOutcome::Back => {
                self.keep_note_draft(&note.run.id, &note.editor);
                Mode::Normal
            }
            NoteOutcome::Confirm if note.editor.text().trim().is_empty() => {
                self.toast("write the note first, or esc to go back", ToastKind::Error);
                Mode::LiveNote(note)
            }
            NoteOutcome::Confirm if note.level == Level::Hard => {
                let cost = crate::notes::command::hard_estimate(&self.ws, &note.run.id);
                Mode::ConfirmHardNote(note, cost)
            }
            NoteOutcome::Confirm => self.send_live_note(note),
        }
    }

    /// Keys of the "stop the agent?" question before a hard note.
    pub(super) fn on_hard_note_key(
        &mut self,
        note: Box<LiveNote>,
        cost: String,
        key: KeyEvent,
    ) -> Mode {
        match key.code {
            KeyCode::Char('y') => self.send_live_note(note),
            KeyCode::Esc => Mode::LiveNote(note),
            _ => Mode::ConfirmHardNote(note, cost),
        }
    }

    /// Add the note (as `auto note` does); on a refusal the editor stays
    /// open, with the text, and says why.
    fn send_live_note(&mut self, note: Box<LiveNote>) -> Mode {
        let opts = NoteOptions {
            run: Some(note.run.id.clone()),
            text: Some(note.editor.text()),
            level: note.level,
            yes: true,
            ..NoteOptions::default()
        };
        // A hard note was confirmed in the dialog before this.
        match crate::notes::command::add(&self.ws, &opts, |_, _| Ok(())) {
            Ok(added) => {
                let how = added.delivery.first().cloned().unwrap_or_default();
                self.toast(
                    format!(
                        "note #{} added to {} · {how}",
                        added.note.id, added.run.flow
                    ),
                    ToastKind::Success,
                );
                self.start_history_load();
                Mode::Normal
            }
            Err(e) => {
                self.toast(format!("{e:#}"), ToastKind::Error);
                Mode::LiveNote(note)
            }
        }
    }

    /// The note box's text for `run`: what was written there before and
    /// backed out of, else empty.
    pub(super) fn take_note_draft(&mut self, run: &str) -> NoteEditor {
        match self.note_draft.take() {
            Some((id, text)) if id == run => NoteEditor::new(&text),
            other => {
                self.note_draft = other;
                NoteEditor::default()
            }
        }
    }

    /// Keep what was written in a note box that was backed out of.
    pub(super) fn keep_note_draft(&mut self, run: &str, editor: &NoteEditor) {
        let text = editor.text();
        self.note_draft = (!text.trim().is_empty()).then(|| (run.to_string(), text));
    }

    /// Keep the same run selected on the Runs tab after history is read
    /// again (`id`: the one selected before).
    pub(super) fn reselect_run(&mut self, id: Option<String>) {
        let i = id
            .and_then(|id| self.listed_runs().position(|r| r.id == id))
            .unwrap_or(0);
        let last = self.listed_runs().count().saturating_sub(1);
        self.lists[Tab::Runs.index()].select(Some(i.min(last)));
    }

    /// When the tab was last read, for its title ("read 4 s ago").
    pub fn history_age(&self) -> Option<Duration> {
        self.history.loaded.map(|t: Instant| t.elapsed())
    }
}

/// soft → now → hard → soft (`back`: the other way).
fn next_level(level: Level, back: bool) -> Level {
    const ORDER: [Level; 3] = [Level::Soft, Level::Now, Level::Hard];
    let i = ORDER.iter().position(|l| *l == level).unwrap_or(0);
    let j = if back { i + ORDER.len() - 1 } else { i + 1 };
    ORDER[j % ORDER.len()]
}
