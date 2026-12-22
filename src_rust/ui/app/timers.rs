//! Timers in the Runs tab (`t` switches the list between runs and
//! timers): every timer, active and ended, with why it ended. `p` pauses
//! or resumes the selected timer; `x` stops it and `F` flushes active
//! timers, each after a confirm dialog: the person at the keyboard is the
//! approval `auto timer stop` and `auto timer flush` ask for.

use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::{App, Mode, Tab, ToastKind};
use crate::timer::{self, By, EndReason, Timer};

/// How often the timers list is read again while it is shown.
const EVERY: Duration = Duration::from_secs(2);

/// The Runs tab's timers list.
#[derive(Debug, Default)]
pub struct TimerPane {
    /// The Runs tab shows timers instead of runs.
    pub shown: bool,
    pub list: Vec<Timer>,
    read_at: Option<Instant>,
}

impl App {
    /// Read the timers (small files; a closed dead timer is recorded so).
    pub(crate) fn read_timers(&mut self) {
        self.timers.list = timer::all(&self.ws.home, true);
        self.timers.read_at = Some(Instant::now());
        let n = self.timers.list.len();
        let list = &mut self.lists[Tab::Runs.index()];
        match list.selected() {
            _ if n == 0 => list.select(None),
            Some(i) if i >= n => list.select(Some(n - 1)),
            None => list.select(Some(0)),
            _ => {}
        }
    }

    /// While shown, read them again every couple of seconds.
    pub(super) fn refresh_timers_if_due(&mut self) {
        if self.timers.shown && self.timers.read_at.is_none_or(|t| t.elapsed() >= EVERY) {
            self.read_timers();
        }
    }

    pub fn selected_timer(&self) -> Option<&Timer> {
        if !self.timers.shown {
            return None;
        }
        self.timers
            .list
            .get(self.lists[Tab::Runs.index()].selected()?)
    }

    /// `t`: runs ⇄ timers.
    pub(super) fn toggle_timers(&mut self) {
        self.timers.shown = !self.timers.shown;
        self.lists[Tab::Runs.index()].select(Some(0));
        self.preview_scroll = 0;
        if self.timers.shown {
            self.read_timers();
        } else {
            self.start_history_load();
        }
    }

    /// Keys while the Runs tab shows timers; true when used.
    pub(super) fn on_timers_key(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Char('t') => self.toggle_timers(),
            KeyCode::Char('r') => self.read_timers(),
            KeyCode::Char('p') => match self.selected_timer().cloned() {
                Some(t) if t.active() => self.toggle_pause(&t),
                Some(_) => self.toast("this timer already ended", ToastKind::Info),
                None => {}
            },
            KeyCode::Char('x') => match self.selected_timer().cloned() {
                Some(t) if t.active() => self.mode = Mode::ConfirmStopTimer(Box::new(t)),
                Some(_) => self.toast("this timer already ended", ToastKind::Info),
                None => {}
            },
            KeyCode::Char('F') => {
                // The ids are taken now: the flush stops what the dialog counted.
                let ids = |scope: Option<&std::path::Path>| -> Vec<String> {
                    timer::command::flushable(&self.ws.home, scope)
                        .into_iter()
                        .map(|t| t.id)
                        .collect()
                };
                let (here, all) = (ids(Some(&self.start_dir)), ids(None));
                if all.is_empty() {
                    self.toast("no active timers to flush", ToastKind::Info);
                } else {
                    self.mode = Mode::ConfirmFlushTimers { here, all };
                }
            }
            KeyCode::Enter => {
                if let Some(t) = self.selected_timer() {
                    let msg = format!(
                        "its runs carry the tag {} (dashboard: Runs, filter by tag)",
                        t.tag()
                    );
                    self.toast(msg, ToastKind::Info);
                }
            }
            _ => return false,
        }
        true
    }

    /// `p`: pause the selected timer, or resume it if it is paused.
    fn toggle_pause(&mut self, t: &Timer) {
        use timer::command::Hold;
        let hold = if t.status == timer::Status::Paused {
            Hold::Resume
        } else {
            Hold::Pause
        };
        match timer::command::hold_with(&self.ws.home, t, hold, By::Ui, false) {
            Ok(_) if hold == Hold::Pause => self.toast(
                format!(
                    "timer {} pauses (after a run in progress); p resumes it",
                    t.id
                ),
                ToastKind::Success,
            ),
            Ok(_) => self.toast(format!("timer {} goes on", t.id), ToastKind::Success),
            Err(e) => self.toast(format!("{e:#}"), ToastKind::Error),
        }
        self.read_timers();
    }

    /// The stop dialog's answer: `s` after its run, `i` interrupting it.
    pub(super) fn on_stop_timer_key(&mut self, t: &Timer, key: KeyEvent) {
        let now = match key.code {
            KeyCode::Char('s') => false,
            KeyCode::Char('i') => true,
            _ => return,
        };
        match timer::command::stop_with(
            &self.ws.home,
            t,
            now,
            By::Ui,
            EndReason::Stopped,
            None,
            false,
        ) {
            Ok(after) if after.active() => self.toast(
                format!("timer {} stops after its current run", after.id),
                ToastKind::Success,
            ),
            Ok(after) => self.toast(format!("timer {} stopped", after.id), ToastKind::Success),
            Err(e) => self.toast(format!("{e:#}"), ToastKind::Error),
        }
        self.read_timers();
    }

    /// The flush dialog's answer: `f` this folder's timers, `a` all —
    /// the ones the dialog counted when it opened.
    pub(super) fn on_flush_timers_key(&mut self, here: &[String], all: &[String], key: KeyEvent) {
        let (ids, scope) = match key.code {
            KeyCode::Char('f') => (here, Some(self.start_dir.clone())),
            KeyCode::Char('a') => (all, None),
            _ => return,
        };
        if ids.is_empty() {
            self.toast("no active timers started in this folder", ToastKind::Info);
            return;
        }
        let result =
            timer::command::flush_with(&self.ws.home, ids, scope.as_deref(), false, By::Ui, false);
        match result {
            Ok((f, _)) => self.toast(
                format!(
                    "flushed {} timer(s); a run in progress finishes first",
                    f.timers.len()
                ),
                ToastKind::Success,
            ),
            Err(e) => self.toast(format!("{e:#}"), ToastKind::Error),
        }
        self.read_timers();
    }
}
