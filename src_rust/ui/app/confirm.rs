//! Confirm dialogs (quit, reset, discard a draft, export, dashboard, first launch, continue
//! a run, stop or flush timers): what
//! they ask and which buttons they offer, defined once for drawing *and*
//! for the keyboard.
//!
//! - `←` `→` / `tab` move between the buttons; `enter` presses the
//!   selected one (the dialog's default to start with).
//! - Each button's own key (`y`, `b`, `esc`, …) presses it directly.
//! - Any other key is ignored, so a stray arrow never dismisses a dialog.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{App, Mode};
use crate::ui::mouse::key;

/// One confirm dialog: its text and buttons (label, key it stands for).
pub struct Confirm {
    pub title: &'static str,
    pub question: String,
    pub buttons: Vec<(&'static str, KeyEvent)>,
    /// The button selected when the dialog opens.
    pub default: usize,
}

impl App {
    /// The confirm dialog the current mode shows, if any.
    pub fn confirm(&self) -> Option<Confirm> {
        let k = |c: char| key(KeyCode::Char(c));
        let esc = key(KeyCode::Esc);
        let dialog = match &self.mode {
            Mode::ConfirmReset => Confirm {
                title: "Reset to defaults",
                question: "Restore every setting to its default value and save?".into(),
                buttons: vec![("Reset  y", k('y')), ("Cancel  esc", esc)],
                default: 1,
            },
            Mode::ConfirmDiscardDraft => Confirm {
                title: "Discard the draft",
                question: "Throw away the flow your agent drafted? Your description stays; drafting it again runs the agent again.".into(),
                buttons: vec![("Discard  y", k('y')), ("Keep it  esc", esc)],
                default: 1,
            },
            Mode::ConfirmQuit if self.dirty() => Confirm {
                title: "Unsaved changes",
                question: if self.create.has_unsaved_proposal() {
                    "Unsaved settings, and an unsaved flow on the Create tab. Quit anyway?"
                } else {
                    "You have unsaved settings. Quit anyway?"
                }
                .into(),
                buttons: vec![("Save & quit  s", k('s')), ("Quit  y", k('y')), ("Stay  esc", esc)],
                default: 0,
            },
            Mode::ConfirmQuit => Confirm {
                title: "Unsaved changes",
                question: "Your flow on the Create tab is not saved. Quit anyway?".into(),
                buttons: vec![("Quit  y", k('y')), ("Stay  esc", esc)],
                default: 1,
            },
            Mode::DashboardStart => Confirm {
                title: "Web dashboard",
                question: "Watch every run live in your browser. Keep it running in the background \
                           (up to 4 hours, even after you quit), or only while auto ui is open?"
                    .into(),
                buttons: vec![("While open  u", k('u')), ("In background  b", k('b')), ("Cancel  esc", esc)],
                default: 0,
            },
            Mode::DashboardRunning(info) => Confirm {
                title: "Web dashboard",
                question: format!(
                    "The dashboard is running in the background at {} and stops by itself in {}.",
                    info.url,
                    info.remaining()
                ),
                buttons: vec![("Open  o", k('o')), ("Stop it  s", k('s')), ("Cancel  esc", esc)],
                default: 0,
            },
            Mode::ConfirmExport(flow) => Confirm {
                title: "Export to your agents",
                question: format!(
                    "Write {flow} as a native command for Claude Code, Copilot, Gemini and Codex?"
                ),
                buttons: vec![("This project  p", k('p')), ("All my projects  u", k('u')), ("Cancel  esc", esc)],
                default: 0,
            },
            Mode::ConfirmCreateHome => Confirm {
                title: "Welcome to auto",
                question: format!(
                    "auto keeps your flows, prompts and skills in {}. Create it now, with three starter flows to try?",
                    crate::ui::browser::pretty_path(&self.ws.home)
                ),
                buttons: vec![("Create  y", k('y')), ("Not now  n", k('n'))],
                default: 0,
            },
            Mode::AddFolders(place, _) => Confirm {
                title: "Add to auto's folders",
                question: format!(
                    "Add {} to auto's folders so its flows show here? Only the folders are saved, in this home's auto.config.json.",
                    crate::ui::wrap::fit_tail(&crate::ui::browser::pretty_path(&place.base), 60),
                ),
                buttons: vec![("Add  y", k('y')), ("Not now  n", k('n'))],
                default: 0,
            },
            Mode::ResumeRun(offer) => Confirm {
                title: "Continue a run",
                question: offer.run.headline(),
                buttons: offer.buttons(),
                default: 0,
            },
            Mode::ConfirmTeach => Confirm {
                title: "Teach your agents",
                question: "Install the auto-flows skill into Claude Code, Copilot, Gemini and Codex, so they can write and run auto flows for you?".into(),
                buttons: vec![("All my projects  u", k('u')), ("This project  p", k('p')), ("Cancel  esc", esc)],
                default: 0,
            },
            Mode::ConfirmHardNote(_, cost) => Confirm {
                title: "Stop the agent?",
                question: cost.clone(),
                buttons: vec![("Stop and add it  y", k('y')), ("Back  esc", esc)],
                default: 1,
            },
            Mode::ConfirmStopTimer(t) => Confirm {
                title: "Stop a timer",
                question: format!(
                    "Stop timer {} (flow {}, {})? Its runs stay in the history.",
                    t.id,
                    t.flow,
                    t.state_line()
                ),
                buttons: vec![("After its run  s", k('s')), ("Interrupt now  i", k('i')), ("Cancel  esc", esc)],
                default: 0,
            },
            Mode::ConfirmFlushTimers { here, all } => Confirm {
                title: "Flush timers",
                question: format!(
                    "Stop active timers: {} started in this folder, {} in all. A run in progress finishes first; the timers stay listed as flushed.",
                    here.len(),
                    all.len()
                ),
                buttons: vec![("This folder  f", k('f')), ("All  a", k('a')), ("Cancel  esc", esc)],
                default: if here.is_empty() { 1 } else { 0 },
            },
            _ => return None,
        };
        Some(dialog)
    }

    /// The selected button of the open confirm dialog.
    pub fn confirm_focus(&mut self) -> usize {
        let Some(dialog) = self.confirm() else {
            return 0;
        };
        // A newly opened dialog starts on its default button.
        let id = std::mem::discriminant(&self.mode);
        if self.focus.0 != Some(id) {
            self.focus = (Some(id), dialog.default);
        }
        self.focus.1.min(dialog.buttons.len().saturating_sub(1))
    }

    /// Keyboard for confirm dialogs. Returns the key the dialog's own
    /// handler should act on, or `None` when the key was used (moving the
    /// selection) or ignored.
    pub(super) fn confirm_key(&mut self, pressed: KeyEvent) -> Option<KeyEvent> {
        let dialog = self.confirm()?;
        let focus = self.confirm_focus();
        let n = dialog.buttons.len();
        let back = pressed.code == KeyCode::BackTab
            || (pressed.code == KeyCode::Tab && pressed.modifiers.contains(KeyModifiers::SHIFT));
        match pressed.code {
            KeyCode::Left | KeyCode::Up | KeyCode::BackTab => {
                self.focus.1 = (focus + n - 1) % n;
                None
            }
            KeyCode::Tab if back => {
                self.focus.1 = (focus + n - 1) % n;
                None
            }
            KeyCode::Right | KeyCode::Down | KeyCode::Tab => {
                self.focus.1 = (focus + 1) % n;
                None
            }
            KeyCode::Enter | KeyCode::Char(' ') => Some(dialog.buttons[focus].1),
            KeyCode::Esc => Some(pressed),
            KeyCode::Char(c) => {
                // Shortcuts are case-insensitive (`Y` works like `y`).
                let lower = c.to_ascii_lowercase();
                dialog
                    .buttons
                    .iter()
                    .find(|(_, k)| k.code == KeyCode::Char(lower))
                    .map(|(_, k)| *k)
            }
            _ => None,
        }
    }
}
