//! The interactive terminal UI (`auto ui`).
//!
//! Browse flows, prompts and skills, follow every run (what it did, what
//! it cost, a note for one in progress, continue one that failed), see
//! which agent CLIs are installed, pick the default brand, manage the
//! content folders, and edit or reset every setting — with the keyboard
//! or the mouse. Running a flow opens the
//! Run wizard (what to work on, settings, review), then closes the UI and
//! hands the run back to the normal CLI path, so output streams to a
//! regular terminal.
//!
//! - `app.rs`     — state and key handling
//! - `render.rs`  — frame layout, tab bar, status bar
//! - `panes.rs`   — per-tab content
//! - `runs.rs`    — the Runs tab: recent runs, what each did and cost,
//!   and the live-note box
//! - `dialogs.rs` — modal dialogs (the Run wizard, folders, input,
//!   confirm, help, continue a run)
//! - `create.rs`  — the Create tab: describe → agent drafts → approve
//! - `chain_builder.rs` — build or edit a chain of flows (`c` on Flows)
//! - `browser.rs` — the file / folder browser
//! - `wizard/`    — the Run wizard's steps, state and keys
//! - `preflight.rs` — the check before a run: can it start, and if not, why
//! - `note.rs`    — the multi-line note editor (`--note`)
//! - `dirs.rs`    — the folder-list manager
//! - `mouse.rs`   — click regions and mouse handling
//! - `text.rs`    — text input and `key=value` parsing
//! - `wrap.rs`    — word wrapping (with hanging indents)
//! - `status.rs`  — the key-hint bar and toasts
//! - `theme.rs`   — colours and reusable styles
//! - `app/run.rs` — the Run wizard's choices, the check before a run, and
//!   launching
//! - `app/resume.rs` — run history, and continuing a failed run
//! - `app/runs.rs` — the Runs tab's data and keys, and live notes

mod app;
mod browser;
mod chain_builder;
mod create;
mod dialogs;
mod dirs;
mod mouse;
mod note;
mod panes;
mod preflight;
mod render;
mod runs;
mod status;
mod text;
mod theme;
mod wizard;
mod wrap;

#[cfg(test)]
mod chain_tests;
#[cfg(test)]
mod first_run_tests;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod resume_tests;
#[cfg(test)]
mod run_tests;
#[cfg(test)]
mod runs_tests;
#[cfg(test)]
mod save_place_tests;
#[cfg(test)]
mod timers_tests;
#[cfg(test)]
mod wizard_tests;

use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{bail, Result};
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyEventKind,
};
use ratatui::crossterm::execute;
use ratatui::DefaultTerminal;

use crate::cli::FlowArgs;
use crate::config::Workspace;

/// A flow the user chose to run from the UI, or a run to continue.
pub struct Launch {
    /// Workspace including any unsaved settings, so the run uses what the
    /// user sees on screen.
    pub ws: Workspace,
    pub flow: String,
    pub args: FlowArgs,
    /// UI state to restore when the user comes back after the run.
    pub resume: Option<Resume>,
    /// Set: continue this earlier run of `flow` (`auto resume`) instead of
    /// starting a new one with `args`.
    pub continue_run: Option<ContinueRun>,
}

/// `auto resume <id>` as chosen in the UI's "Continue a run" dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinueRun {
    pub id: String,
    /// `--note`: an instruction added to the prompt.
    pub note: Option<String>,
    /// `--recheck`: check hand-made fixes without an agent.
    pub recheck: bool,
    /// `--continue`: reopen each failed unit's agent conversation.
    pub continue_conversation: bool,
}

impl Launch {
    /// The line printed before the run, once the UI has stepped aside:
    /// "running <flow> on <targets> · ctrl+c stops it".
    pub fn headline(&self) -> String {
        if let Some(c) = &self.continue_run {
            let how = if c.recheck {
                "rechecking"
            } else {
                "continuing"
            };
            return format!("{how} {} (run {}) · ctrl+c stops it", self.flow, c.id);
        }
        let on = match self.args.paths.as_slice() {
            [] => String::new(),
            [one] => format!(" on {}", short_path(one)),
            [first, rest @ ..] => format!(" on {} and {} more", short_path(first), rest.len()),
        };
        let then = if self.args.then.is_empty() {
            String::new()
        } else {
            format!(" then {}", self.args.then.join(", then "))
        };
        if self.args.dry_run {
            format!(
                "dry run of {}{then}{on} · nothing runs, auto shows what would",
                self.flow
            )
        } else {
            format!("running {}{then}{on} · ctrl+c stops it", self.flow)
        }
    }
}

/// A target as the headline names it: relative to here, else `~/…`.
fn short_path(p: &str) -> String {
    let path = Path::new(p);
    let here = std::env::current_dir().ok();
    match here.as_deref().map(|h| (h, path.strip_prefix(h))) {
        Some((_, Ok(rel))) if rel.as_os_str().is_empty() => "this folder".to_string(),
        Some((_, Ok(rel))) => rel.display().to_string(),
        _ => browser::pretty_path(path),
    }
}

/// Opaque UI state carried across a run (settings baseline, Create tab,
/// Run wizard choices, selection).
pub struct Resume(app::Carry);

/// How often the UI redraws while idle (drives the scan animation and toasts).
const TICK: Duration = Duration::from_millis(120);

/// Run the UI until the user quits. Returns a flow to launch (or a run to
/// continue), if any.
/// `select` pre-selects a flow (used when coming back after a run).
pub fn run(ws: Workspace, resume: Option<Resume>) -> Result<Option<Launch>> {
    if !io::stdout().is_terminal() {
        bail!("`auto ui` needs an interactive terminal");
    }
    let mut app = app::App::new(ws);
    match resume {
        Some(Resume(carry)) => app.restore(carry),
        // First open of this session: settle where the user's flows live.
        None => app.welcome_if_needed(),
    }
    let mut terminal = ratatui::init();
    // Pasted text arrives whole (`Event::Paste`), so a multi-line paste
    // can't press enter in a text box.
    set_paste(true);
    // ratatui's hook restores the screen on panic; also release the mouse
    // and paste mode, or the shell would keep receiving their escape codes.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(io::stdout(), DisableMouseCapture, DisableBracketedPaste);
        previous(info);
    }));

    let result = event_loop(&mut terminal, &mut app);
    set_mouse(false);
    set_paste(false);
    ratatui::restore();
    result?;
    let mut launch = app.launch.take();
    if let Some(l) = launch.as_mut() {
        l.resume = Some(Resume(app.carry()));
    }
    Ok(launch)
}

fn set_mouse(on: bool) {
    let mut out = io::stdout();
    let _ = if on {
        execute!(out, EnableMouseCapture)
    } else {
        execute!(out, DisableMouseCapture)
    };
    let _ = out.flush();
}

/// Bracketed paste on or off (a terminal without it ignores the request).
fn set_paste(on: bool) {
    let mut out = io::stdout();
    let _ = if on {
        execute!(out, EnableBracketedPaste)
    } else {
        execute!(out, DisableBracketedPaste)
    };
    let _ = out.flush();
}

fn event_loop(terminal: &mut DefaultTerminal, app: &mut app::App) -> Result<()> {
    let mut mouse_on = false;
    while !app.quit {
        // Follow the Mouse setting live, so toggling it takes effect at once.
        if app.ws.config.mouse != mouse_on {
            mouse_on = app.ws.config.mouse;
            set_mouse(mouse_on);
        }
        app.tick();
        terminal.draw(|frame| render::draw(frame, app))?;

        if event::poll(TICK)? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => app.on_key(key),
                Event::Mouse(ev) if mouse_on => mouse::on_mouse(app, ev),
                Event::Paste(text) => app.on_paste(&text),
                _ => {}
            }
        }

        if let Some(path) = app.pending_edit.take() {
            set_mouse(false);
            mouse_on = false;
            if let Err(e) = open_in_editor(terminal, &path) {
                app.toast(
                    format!(
                        "could not open your editor: {e:#} · set $VISUAL or $EDITOR to the one you use (the file is {})",
                        browser::pretty_path(&path)
                    ),
                    app::ToastKind::Error,
                );
            }
            if path == app.ws.config_path() {
                app.reload_config();
            } else {
                app.reload();
                app.select_flow_file(&path);
            }
        }
    }
    Ok(())
}

/// The editor command: `$VISUAL`, `$EDITOR`, else a platform default.
fn editor_command() -> Vec<String> {
    let configured = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .ok();
    match configured.filter(|e| !e.trim().is_empty()) {
        Some(e) => split_editor(&e),
        None if cfg!(windows) => vec!["notepad".into()],
        None if cfg!(target_os = "macos") => vec!["open".into(), "-W".into(), "-t".into()],
        None => vec!["vi".into()],
    }
}

/// `code --wait` → ["code", "--wait"]; a path with spaces stays whole
/// (`C:\Program Files\Editor\ed.exe`, or quoted: `"C:\…\ed.exe" -w`).
fn split_editor(e: &str) -> Vec<String> {
    let e = e.trim();
    if Path::new(e).is_file() {
        return vec![e.to_string()];
    }
    if let Some(rest) = e.strip_prefix('"') {
        if let Some((program, args)) = rest.split_once('"') {
            let mut out = vec![program.to_string()];
            out.extend(args.split_whitespace().map(str::to_string));
            return out;
        }
    }
    e.split_whitespace().map(str::to_string).collect()
}

/// Suspend the UI, open `path` in the editor, resume — even if it fails.
fn open_in_editor(terminal: &mut DefaultTerminal, path: &Path) -> Result<()> {
    let cmd = editor_command();
    set_paste(false);
    ratatui::restore();
    let status = Command::new(&cmd[0]).args(&cmd[1..]).arg(path).status();
    *terminal = ratatui::init();
    set_paste(true);
    terminal.clear()?;
    let status = status?;
    if !status.success() {
        bail!("{} exited with {status}", cmd[0]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::app::{App, Mode, Tab};
    use super::run_tests::focus;
    use super::wizard::{Field, Row, Target};
    use super::{mouse, render};
    use crate::config::Workspace;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{
        KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    use ratatui::Terminal;

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn click(app: &mut App, x: u16, y: u16) {
        let ev = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        };
        mouse::on_mouse(app, ev);
    }

    fn workspace() -> Workspace {
        Workspace::load(Some(std::path::Path::new(env!("CARGO_MANIFEST_DIR")))).unwrap()
    }

    /// Print the frame when AUTO_UI_DUMP is set (for eyeballing layouts).
    fn dump(term: &Terminal<TestBackend>, label: &str) {
        if std::env::var_os("AUTO_UI_DUMP").is_some() {
            println!("=== {label}\n{}", term.backend());
        }
    }

    /// Render every tab and dialog at a small and a large size; catches
    /// layout panics (e.g. zero-sized areas) without a real terminal.
    #[test]
    fn renders_every_tab_and_dialog() {
        for (w, h) in [(40, 12), (72, 30), (140, 40)] {
            let mut app = App::new(workspace());
            let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
            for tab in Tab::ALL {
                term.draw(|f| render::draw(f, &mut app)).unwrap();
                press(&mut app, KeyCode::Down);
                term.draw(|f| render::draw(f, &mut app)).unwrap();
                if w > 100 || (w == 72 && tab == Tab::Create) {
                    dump(&term, tab.title());
                }
                press(&mut app, KeyCode::Tab);
            }
            press(&mut app, KeyCode::Char('?'));
            term.draw(|f| render::draw(f, &mut app)).unwrap();
            press(&mut app, KeyCode::Esc);

            // The Run wizard.
            press(&mut app, KeyCode::Enter);
            assert!(matches!(app.mode, Mode::RunWizard(_)));
            term.draw(|f| render::draw(f, &mut app)).unwrap();
            if w > 100 {
                dump(&term, "run wizard");
            }
            press(&mut app, KeyCode::Esc);

            // Folder manager and its picker.
            press(&mut app, KeyCode::Char('7'));
            press(&mut app, KeyCode::Up);
            while app.selected() != 0 {
                press(&mut app, KeyCode::Up);
            }
            press(&mut app, KeyCode::Enter);
            assert!(matches!(app.mode, Mode::EditDirs(_)));
            term.draw(|f| render::draw(f, &mut app)).unwrap();
            if w > 100 {
                dump(&term, "folders dialog");
            }
            press(&mut app, KeyCode::Char('a'));
            term.draw(|f| render::draw(f, &mut app)).unwrap();
            if w > 100 {
                dump(&term, "folder picker");
            }
            press(&mut app, KeyCode::Esc);
            press(&mut app, KeyCode::Esc);
            assert!(matches!(app.mode, Mode::Normal));
        }
    }

    /// ←/→ leave the Settings tab like any other tab (regression: they used
    /// to be captured for cycling values, trapping the user in Settings).
    #[test]
    fn arrows_leave_settings() {
        let mut app = App::new(workspace());
        press(&mut app, KeyCode::Char('7'));
        assert_eq!(app.tab, Tab::Settings);
        press(&mut app, KeyCode::Right);
        assert_eq!(app.tab, Tab::Flows);
        press(&mut app, KeyCode::Left);
        assert_eq!(app.tab, Tab::Settings);
        press(&mut app, KeyCode::Left);
        assert_eq!(app.tab, Tab::Brands);
    }

    /// One run per file (step 1) and parallel runs (step 2) reach the
    /// launched flow.
    #[test]
    fn run_wizard_options_reach_the_launch() {
        let mut app = App::new(workspace());
        // A plain flow (no chain, no required variable), whatever else the
        // checkout's flows/ folder holds.
        let plain = app
            .catalog
            .flows
            .iter()
            .position(|f| f.chain.is_empty() && f.vars.iter().all(|v| !v.required))
            .expect("a flow without required variables");
        app.select(plain);
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::RunWizard(_)));
        focus(&mut app, &Row::Choice(Target::Files));
        press(&mut app, KeyCode::Enter); // the browser
        press(&mut app, KeyCode::Char('.')); // mark this folder
        press(&mut app, KeyCode::Esc); // done
        focus(&mut app, &Row::Each);
        press(&mut app, KeyCode::Enter); // one run per file
        assert!(app.run_choices.each);
        press(&mut app, KeyCode::Right); // Settings
        focus(&mut app, &Row::Field(Field::Jobs));
        press(&mut app, KeyCode::Enter); // 2 at a time
        press(&mut app, KeyCode::Enter); // 4 at a time
        assert_eq!(app.run_choices.jobs, 4);
        let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        app.on_key(ctrl('d')); // dry run
        let launch = app.launch.take().expect("a launch");
        assert!(launch.args.dry_run && launch.args.each);
        assert_eq!(launch.args.jobs, Some(4));
    }

    /// Clicking a tab, a row, and a status-bar key behaves like the keys.
    #[test]
    fn mouse_clicks_follow_the_hit_map() {
        let mut app = App::new(workspace());
        let mut term = Terminal::new(TestBackend::new(140, 40)).unwrap();
        term.draw(|f| render::draw(f, &mut app)).unwrap();

        let (rect, _) = app
            .hits
            .tabs
            .iter()
            .find(|(_, t)| *t == Tab::Prompts)
            .copied()
            .unwrap();
        click(&mut app, rect.x + 1, rect.y);
        assert_eq!(app.tab, Tab::Prompts);

        term.draw(|f| render::draw(f, &mut app)).unwrap();
        let (row, idx) = app
            .hits
            .items
            .iter()
            .find(|(_, i)| *i == 1)
            .copied()
            .unwrap();
        click(&mut app, row.x + 2, row.y);
        assert_eq!(app.selected(), idx);

        // Back to Flows; clicking the selected flow opens the Run wizard.
        let first_tab = app.hits.tabs[0].0;
        click(&mut app, first_tab.x + 1, first_tab.y);
        term.draw(|f| render::draw(f, &mut app)).unwrap();
        let (row, _) = app.hits.items[0];
        click(&mut app, row.x + 2, row.y);
        assert!(matches!(app.mode, Mode::RunWizard(_)));

        // A click outside the dialog dismisses it.
        term.draw(|f| render::draw(f, &mut app)).unwrap();
        click(&mut app, 0, 0);
        assert!(matches!(app.mode, Mode::Normal));

        // Status-bar "?" opens help.
        term.draw(|f| render::draw(f, &mut app)).unwrap();
        let help = app
            .hits
            .status
            .iter()
            .find(|(_, k)| k.code == KeyCode::Char('?'))
            .copied()
            .unwrap();
        click(&mut app, help.0.x + 1, help.0.y);
        assert!(matches!(app.mode, Mode::Help));
    }
}
