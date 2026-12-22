//! ◆ auto — Set the route once. auto drives the distance.
//!
//! Launches long AI-agent *flows* (prompts + skills + target files,
//! described in JSON) with one short command, through Claude Code, Copilot
//! CLI, Gemini CLI, Codex or any template-defined agent CLI.
//!
//! Module map (shared backbone):
//! - [`config`]    — `auto.config.json`, home resolution, defaults
//! - [`settings`]  — dotted setting keys shared by `auto config` and the UI
//! - [`catalog`]   — discovery of flows, prompts and skills
//! - [`compose`]   — flow + options → brand-neutral agent requests
//! - [`brands`]    — the `Brand` trait plus one sub-folder per agent CLI
//! - [`exec`]      — execution engine: units, parallelism, retries,
//!   fallback, checks, reports
//! - [`usage`]     — tokens / cost / final message from CLI JSON output
//! - [`compare`]   — the same flow on several agents, side by side
//! - [`export`]    — flows as each agent's native commands and skills
//! - [`authoring`] — agents draft flows, users approve them
//! - [`history`]   — run records under `<home>/runs` (feeds the dashboard)
//! - [`dashboard`] — local web portal: every run, live
//! - [`scan`]      — `--scan` detection of installed CLIs
//! - [`ui`]        — the interactive terminal UI
//! - [`actions`], [`commands`], [`term`], [`cli`], [`scaffold`] — command plumbing

mod access;
mod actions;
mod authoring;
mod brands;
mod catalog;
mod chain;
mod cli;
mod commands;
mod compare;
mod compose;
mod config;
mod dashboard;
mod dirspec;
mod exec;
mod export;
mod handover;
mod history;
mod ids;
mod kat;
mod notes;
mod resume;
mod scaffold;
mod scan;
mod settings;
mod term;
mod timer;
mod tree;
mod ui;
mod usage;

use std::process::ExitCode;

use anyhow::Result;
use clap::Parser;

use cli::{Cli, Command, ConfigAction, ExternalFlow, KatCmd, ListWhat, TimerCmd};
use config::Workspace;
use export::ExportOptions;

fn main() -> ExitCode {
    // Claude Code's live-note hook: answered before anything else is loaded.
    if let Some(code) = notes::hook::intercept() {
        return code;
    }
    quiet_on_closed_output();
    let cli = Cli::parse();
    match dispatch(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            term::error(&format!("{err:#}"));
            ExitCode::FAILURE
        }
    }
}

/// Exit code of a process whose reader went away (128 + SIGPIPE), what
/// `auto … | head` would report had auto been killed by the signal.
const CLOSED_OUTPUT_EXIT: i32 = 141;

/// `auto … | head`: once the reader is gone, `println!` panics ("failed
/// printing to stdout: Broken pipe"). Stop quietly instead, like other
/// command-line tools. SIGPIPE itself stays ignored: auto writes prompts to
/// agents' stdin, and an agent that exits early must not kill auto.
fn quiet_on_closed_output() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if output_closed(info) {
            std::process::exit(CLOSED_OUTPUT_EXIT);
        }
        previous(info);
    }));
}

/// Whether a panic is std's "failed printing to stdout/stderr" (the reader
/// closed the pipe; the OS message differs per platform).
fn output_closed(info: &std::panic::PanicHookInfo) -> bool {
    let payload = info.payload();
    let msg = payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .unwrap_or("");
    msg.starts_with("failed printing to stdout") || msg.starts_with("failed printing to stderr")
}

fn dispatch(cli: Cli) -> Result<()> {
    // A config that does not parse must not lock the user out of the
    // commands that fix it: `config reset`, `config path`, and the UI.
    let (mut ws, load_error) = Workspace::load_or_defaults(cli.home.as_deref());
    if let Some(err) = load_error {
        let repairable = cli.ui
            || matches!(
                cli.command,
                Some(Command::Ui)
                    | Some(Command::Dashboard { .. })
                    | Some(Command::Config {
                        action: Some(ConfigAction::Reset { .. } | ConfigAction::Path)
                    })
            );
        if !repairable {
            return Err(err.context("fix the file, or restore defaults with `auto config reset`"));
        }
        term::warn(&format!(
            "{err:#} — using defaults until it is fixed or reset"
        ));
    }
    // Commands that never read flows must not create ~/.auto as a side effect.
    // Commands that never read flows don't create ~/.auto; the UI asks the
    // user first (see ui::app).
    let needs_home = !cli.scan
        && !cli.ui
        && !matches!(
            cli.command,
            Some(Command::Guide)
                | Some(Command::Scan { .. })
                | Some(Command::Ui)
                | Some(Command::Dashboard { .. })
        );
    if needs_home && scaffold::ensure_user_home(&mut ws)? {
        term::success(&format!(
            "welcome! created {} with three starter flows — yours to edit",
            ws.home.display()
        ));
        term::dim(&format!(
            "  Remove it any time (`rm -rf {}`); repositories can carry their own home with an auto.config.json.",
            ws.home.display()
        ));
    }

    if cli.scan {
        return commands::scan(&mut ws, false);
    }
    if cli.list {
        commands::list(&ws, ListWhat::All);
        return Ok(());
    }
    if cli.ui {
        return open_ui(ws);
    }

    match cli.command {
        None => {
            commands::list(&ws, ListWhat::Flows);
            term::dim("Run a flow: `auto <flow> -p <file>` · create one: `auto create \"…\"` · everything in one place: `auto ui`");
            Ok(())
        }
        Some(Command::List { what, json: true }) => commands::list_json(&ws, what),
        Some(Command::List { what, .. }) => {
            commands::list(&ws, what);
            Ok(())
        }
        Some(Command::Show { flow, json: true }) => commands::show_json(&ws, &flow),
        Some(Command::Show { flow, .. }) => commands::show(&ws, &flow),
        Some(Command::Run { flow, args, timer }) => run_or_time(&ws, &flow, args, timer),
        Some(Command::Timer { action }) => match action {
            TimerCmd::List {
                all,
                active,
                ended,
                json,
            } => timer::command::list(
                &ws,
                timer::command::ListOpts {
                    all,
                    active,
                    ended,
                    json,
                },
            ),
            TimerCmd::Status {
                name,
                all,
                ended,
                json,
            } => timer::command::status(&ws, name.as_deref(), all, ended, json),
            TimerCmd::Show { id, json } => timer::command::show(&ws, &id, json),
            TimerCmd::Wait {
                id,
                next,
                after,
                timeout,
                json,
            } => timer::command::wait(&ws, &id, next, after, timeout, json),
            TimerCmd::Stop { id, now, json } => timer::command::stop(&ws, &id, now, json),
            TimerCmd::Pause { id, json } => {
                timer::command::hold(&ws, &id, timer::command::Hold::Pause, json)
            }
            TimerCmd::Resume { id, json } => {
                timer::command::hold(&ws, &id, timer::command::Hold::Resume, json)
            }
            TimerCmd::Flush { all, now, json } => timer::command::flush(&ws, all, now, json),
            TimerCmd::Serve { id } => timer::serve::serve(&ws, &id),
        },
        Some(Command::Handover { action, drive }) => {
            use cli::HandoverCmd as H;
            match action {
                Some(H::New { to, since, json }) => {
                    handover::new(&ws, to.as_deref(), since.as_deref(), json).map(|_| ())
                }
                Some(H::Check {
                    id,
                    stage,
                    run,
                    allow,
                    require_commit,
                    waive,
                    json,
                }) => {
                    let opts = handover::CheckOpts {
                        run,
                        allow,
                        require_commit,
                        required: vec![],
                    };
                    handover::check(&ws, id.as_deref(), stage.as_deref(), &opts, waive, json)
                        .map(|_| ())
                }
                Some(H::Status { id, all, json }) => handover::status(id.as_deref(), all, json),
                Some(H::Next { id, side, json }) => {
                    handover::next(id.as_deref(), side.as_deref(), json)
                }
                Some(H::Cancel { id }) => handover::cancel(&ws, &id),
                Some(H::Detach { name, log, command }) => {
                    print!(
                        "{}",
                        handover::procs::detach(&name, log.as_deref(), &command)?
                    );
                    Ok(())
                }
                None => handover::driver::drive(&ws, drive),
            }
        }
        Some(Command::Kat { action }) => match action {
            KatCmd::Check {
                file,
                root,
                max_bytes,
                json,
            } => kat::command::check(&file, &root, max_bytes, json),
            KatCmd::Show { file, json } => kat::command::show(&file, json),
        },
        Some(Command::Takeover { name, json }) => {
            handover::takeover::takeover(&ws, name.as_deref(), json)
        }
        Some(Command::Resume {
            id,
            from,
            as_is,
            recheck,
            continue_conversation,
            again,
            overrides,
        }) => resume::resume(
            &ws,
            resume::ResumeOptions {
                id,
                from,
                as_is,
                recheck,
                again,
                continue_conversation,
                overrides,
                origin: None,
            },
        ),
        Some(Command::Note {
            args,
            now,
            hard,
            file,
            yes,
            list,
            json,
        }) => notes::command::note(
            &ws,
            cli::note_options(args, now, hard, file, yes, list, json)?,
        ),
        Some(Command::Dashboard {
            port,
            no_open,
            background,
            foreground,
            stop,
            status,
            serve_background,
        }) => {
            use dashboard::background::How;
            let how = match () {
                _ if serve_background => How::Child,
                _ if stop => How::Stop,
                _ if status => How::Status,
                _ if background => How::Background,
                _ if foreground => How::Foreground,
                _ => How::Ask,
            };
            dashboard::background::command(&ws, how, port, !no_open)
        }
        Some(Command::Scan { apply }) => commands::scan(&mut ws, apply),
        Some(Command::Ui) => open_ui(ws),
        Some(Command::Config { action }) => commands::config(&mut ws, action),
        Some(Command::Init) => commands::init(&ws),
        Some(Command::Create {
            description,
            name,
            brand,
            yes,
            to,
        }) => actions::create(
            &ws,
            &description.join(" "),
            name.as_deref(),
            brand.as_deref(),
            yes,
            to.as_deref(),
        ),
        Some(Command::New { name, to }) => actions::new_flow(&ws, &name, to.as_deref()),
        Some(Command::Guide) => {
            print!("{}", include_str!("../agent_start_here.md"));
            Ok(())
        }
        Some(Command::Export {
            flows,
            to,
            user,
            out,
            force,
            dry_run,
            link,
            check,
            json,
        }) => {
            let opts = ExportOptions {
                brands: to,
                user,
                out: actions::cwd_or(out)?,
                force,
                dry_run,
                link,
                check,
            };
            actions::export(&ws, &flows, opts, json)
        }
        Some(Command::Teach {
            to,
            user,
            out,
            force,
        }) => {
            let opts = ExportOptions {
                brands: to,
                user,
                out: actions::cwd_or(out)?,
                force,
                dry_run: false,
                link: false,
                check: false,
            };
            actions::teach(&ws, opts)
        }
        Some(Command::Compare {
            flow,
            brands,
            paths,
            vars,
            check,
            judge,
            timeout,
            keep,
            tags,
            json,
            report,
            markdown,
        }) => {
            let opts = compare::CompareOptions {
                brands,
                paths,
                vars,
                check,
                judge,
                timeout: timeout.map(std::time::Duration::from_secs),
                keep,
            };
            actions::compare(
                &ws,
                &flow,
                opts,
                &tags,
                json,
                report.as_deref(),
                markdown.as_deref(),
            )
        }
        Some(Command::Flow(raw)) => {
            let parsed = ExternalFlow::try_parse_from(raw).unwrap_or_else(|e| e.exit());
            // `--home` may also follow the flow name: `auto <flow> --home DIR`.
            if let Some(home) = parsed.home.as_deref() {
                ws = Workspace::load(Some(home))?;
            }
            run_or_time(&ws, &parsed.flow, parsed.args, parsed.timer)
        }
    }
}

/// `auto <flow> …`: one run, or a timer when `--every`/`--delay` is given.
fn run_or_time(ws: &Workspace, flow: &str, args: cli::FlowArgs, t: cli::TimerArgs) -> Result<()> {
    if t.requested() {
        return timer::create::start(ws, flow, args, t);
    }
    timer::create::refuse_stray(&t)?;
    actions::run_flow(ws, flow, args, history::Origin::Cli)
}

/// Open the UI. When the user runs a flow from it (or continues a failed
/// run), the UI steps aside so the agent's output streams to the normal
/// terminal; afterwards the user can return to the UI (with that flow
/// still selected) or quit.
fn open_ui(mut ws: Workspace) -> Result<()> {
    let mut resume: Option<ui::Resume> = None;
    loop {
        let Some(mut launch) = ui::run(ws, resume.take())? else {
            return Ok(());
        };
        println!(
            "\n{} {}\n",
            term::accent("◆"),
            term::silver(&launch.headline())
        );
        let result = match launch.continue_run.take() {
            Some(c) => continue_run(&launch.ws, c),
            None => actions::run_flow(&launch.ws, &launch.flow, launch.args, history::Origin::Ui),
        };
        if let Err(e) = &result {
            term::error(&format!("{e:#}"));
        }
        if !return_to_ui()? {
            return result;
        }
        ws = launch.ws;
        resume = launch.resume.take();
    }
}

/// `auto resume <id>` chosen in the UI. The run continues in its own
/// folder; the UI comes back in the one it was opened in.
fn continue_run(ws: &Workspace, c: ui::ContinueRun) -> Result<()> {
    let here = std::env::current_dir();
    let result = resume::resume(
        ws,
        resume::ResumeOptions {
            id: Some(c.id),
            recheck: c.recheck,
            continue_conversation: c.continue_conversation,
            overrides: cli::FlowArgs {
                note: c.note,
                ..Default::default()
            },
            origin: Some(history::Origin::Ui),
            ..Default::default()
        },
    );
    if let Ok(dir) = here {
        let _ = std::env::set_current_dir(dir);
    }
    result
}

/// After a run: back to the UI (enter) or quit (q)? One key press on a
/// terminal; a typed line where keys can't be read one at a time.
fn return_to_ui() -> Result<bool> {
    use std::io::{IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return Ok(false);
    }
    print!(
        "\n{} {}  ",
        term::accent("◆"),
        term::accent("enter: back to auto ui · q: quit")
    );
    std::io::stdout().flush()?;
    let back = match one_key() {
        Ok(back) => back,
        Err(_) => one_line()?,
    };
    println!();
    Ok(back)
}

/// Read a single key in raw mode: enter → true; q, esc, ctrl+c → false.
/// Keys pressed while the run was going are not an answer.
fn one_key() -> Result<bool> {
    use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
    use ratatui::crossterm::terminal;
    terminal::enable_raw_mode()?;
    let answer = (|| -> Result<bool> {
        while event::poll(std::time::Duration::ZERO)? {
            event::read()?;
        }
        loop {
            let Event::Key(k) = event::read()? else {
                continue;
            };
            if k.kind != KeyEventKind::Press {
                continue;
            }
            let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
            match k.code {
                KeyCode::Enter => return Ok(true),
                KeyCode::Char('q' | 'Q') | KeyCode::Esc => return Ok(false),
                KeyCode::Char('c' | 'd') if ctrl => return Ok(false),
                _ => {}
            }
        }
    })();
    let _ = terminal::disable_raw_mode();
    answer
}

/// The same answer as a typed line (q to quit, anything else goes back).
fn one_line() -> Result<bool> {
    use std::io::BufRead;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    Ok(!matches!(answer.trim(), "q" | "Q" | "quit"))
}
