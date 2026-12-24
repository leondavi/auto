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
mod runs;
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

/// The stack auto's work runs on. Windows gives a program's main thread
/// 1 MB, and clap's parser for auto's many commands, with the work below
/// it, can need more than that in a debug build (`cargo test` on Windows
/// overflowed it); macOS and Linux give 8 MB. One size everywhere.
const STACK_BYTES: usize = 8 << 20;

fn main() -> ExitCode {
    match std::thread::Builder::new()
        .name("auto".into())
        .stack_size(STACK_BYTES)
        .spawn(run_main)
    {
        // A panic was reported by the hook already: end as one would.
        Ok(work) => work
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
        // No thread (no memory for its stack): do the work here instead.
        Err(_) => run_main(),
    }
}

fn run_main() -> ExitCode {
    // Claude Code's live-note hook: answered before anything else is loaded.
    if let Some(code) = notes::hook::intercept() {
        return code;
    }
    quiet_on_closed_output();
    let cli = Cli::try_parse().unwrap_or_else(|e| usage_error(e));
    let json = cli.wants_json();
    match dispatch(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            report_error(&err, json);
            ExitCode::FAILURE
        }
    }
}

/// An error, for people on stderr (with its hint on the next line) and,
/// when the command was asked for JSON and printed none yet, as one
/// `{"kind": "error", "error": …, "hint": …}` object on stdout. The exit
/// status stays 1 either way.
fn report_error(err: &anyhow::Error, json: bool) {
    let hint = term::hint_of(err);
    term::error(&format!("{err:#}"));
    if let Some(h) = &hint {
        term::hint(h);
    }
    if json && !term::json_printed() {
        let v = serde_json::json!({
            "kind": "error",
            "error": format!("{err:#}"),
            "hint": hint,
            "exit": 1,
        });
        let _ = term::json(&v);
    }
}

/// A command line clap can't parse (exit 2, its message on stderr). Asked
/// for `--json`, stdout also gets one `{"kind": "error", "exit": 2, …}`
/// object, so a parser never meets an empty stdout. Help and version
/// requests aren't errors.
fn usage_error(e: clap::Error) -> ! {
    use clap::error::ErrorKind;
    let json = std::env::args()
        .take_while(|a| a != "--")
        .any(|a| a == "--json");
    let shown = matches!(
        e.kind(),
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );
    if json && !shown {
        let text = e.render().to_string();
        let first = text.lines().next().unwrap_or("").trim();
        let message = first.strip_prefix("error: ").unwrap_or(first);
        let _ = term::json(&serde_json::json!({
            "kind": "error",
            "error": message,
            "hint": "the command line didn't parse: see `auto <command> --help`",
            "exit": 2,
        }));
    }
    e.exit()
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

fn dispatch(mut cli: Cli) -> Result<()> {
    let json = cli.wants_json();
    // `auto <flow> …` is parsed here, before anything is loaded, so that
    // `--home` after the flow name picks the home everything below uses.
    let external = match &cli.command {
        Some(Command::Flow(raw)) => {
            let parsed = ExternalFlow::try_parse_from(raw).unwrap_or_else(|e| usage_error(e));
            if parsed.home.is_some() {
                cli.home = parsed.home.clone();
            }
            Some(parsed)
        }
        _ => None,
    };
    if let Some(home) = cli.home.as_deref() {
        let personal = config::default_user_home().is_some_and(|u| u == home);
        if !home.exists() && !personal && !creates_home_dir(&cli) {
            term::warn(&format!(
                "--home {} does not exist: using defaults (and any flows in your user home)",
                home.display()
            ));
        }
    }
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
    } else if let Ok(text) = std::fs::read_to_string(ws.config_path()) {
        for w in config::key_warnings(&text) {
            term::warn(&w);
        }
    }
    // The personal home (~/.auto, with starter flows) is created only by
    // commands a person uses to get going; read-only and agent-facing
    // commands, and anything asked for JSON, never create it. The UI asks
    // first (see ui::app). The welcome goes to stderr.
    if !json && seeds_home(&cli) && scaffold::ensure_user_home(&mut ws)? {
        eprintln!(
            "{} welcome! created {} with three starter flows — yours to edit",
            term::green("✓"),
            ws.home.display()
        );
        eprintln!(
            "{}",
            term::muted(&format!(
                "  Remove it any time (`rm -rf {}`); repositories can carry their own home with an auto.config.json.",
                ws.home.display()
            ))
        );
    }

    if cli.scan {
        return commands::scan(&mut ws, false, false);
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
                    name,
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
                    let id = name.or(id);
                    handover::check(&ws, id.as_deref(), stage.as_deref(), &opts, waive, json)
                        .map(|_| ())
                }
                Some(H::Status {
                    name,
                    id,
                    all,
                    json,
                }) => handover::status(name.or(id).as_deref(), all, json),
                Some(H::Next {
                    name,
                    id,
                    side,
                    json,
                }) => handover::next(name.or(id).as_deref(), side.as_deref(), json),
                Some(H::Cancel { name, id }) => {
                    let id = name.or(id).expect("clap requires one");
                    handover::cancel(&ws, &id)
                }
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
                _ if !term::interactive() => {
                    return Err(term::hinted(
                        "`auto dashboard` serves until it is stopped, and there is no terminal to ask whether to run it in the background",
                        "pass --background (returns at once, serves up to 4 hours; stop it with `auto dashboard --stop`) or --foreground (serves here until killed)",
                    ));
                }
                _ => How::Ask,
            };
            dashboard::background::command(&ws, how, port, !no_open)
        }
        Some(Command::Runs {
            here,
            status,
            tag,
            flow,
            limit,
            json,
        }) => runs::list(
            &ws,
            here,
            status,
            (tag.as_deref(), flow.as_deref()),
            limit,
            json,
        ),
        Some(Command::Scan { apply, json }) => commands::scan(&mut ws, apply, json),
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
            max_cost,
            dry_run,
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
                max_cost,
                dry_run,
                budget: None,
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
        Some(Command::Flow(_)) => {
            let parsed = external.expect("parsed above");
            refuse_command_typo(&ws, &parsed.flow)?;
            if let Some(word) = parsed.stray.first() {
                return Err(term::hinted(
                    &format!("unexpected word '{word}' after the flow name"),
                    &format!(
                        "targets go after -p: {} -p {word}{}",
                        cli::run_command(&parsed.flow),
                        if parsed.stray.len() > 1 {
                            " -p …"
                        } else {
                            ""
                        }
                    ),
                ));
            }
            run_or_time(&ws, &parsed.flow, parsed.args, parsed.timer)
        }
    }
}

/// Commands that create the personal home (`~/.auto` with its starter
/// flows) when it doesn't exist yet: the ones a person starts with, and
/// the ones that write flows. Never with `--json` (see `dispatch`).
fn seeds_home(cli: &Cli) -> bool {
    if cli.scan || cli.ui {
        return false;
    }
    if cli.list {
        return true;
    }
    matches!(
        cli.command,
        None | Some(
            Command::List { .. }
                | Command::Show { .. }
                | Command::Run { .. }
                | Command::Flow(_)
                | Command::Init
                | Command::Create { .. }
                | Command::New { .. }
                | Command::Export { .. }
                | Command::Teach { .. }
                | Command::Compare { .. }
        )
    )
}

/// Commands for which a `--home` folder that doesn't exist yet is normal
/// (they create it).
fn creates_home_dir(cli: &Cli) -> bool {
    matches!(
        cli.command,
        Some(Command::Init | Command::New { .. } | Command::Create { .. })
            | Some(Command::Config {
                action: Some(ConfigAction::Set { .. } | ConfigAction::Reset { .. })
            })
    )
}

/// `auto lsit`: no flow of that name, but close to a command. Say so,
/// instead of only "no flow named 'lsit'".
fn refuse_command_typo(ws: &Workspace, name: &str) -> Result<()> {
    let cat = catalog::Catalog::load(ws);
    if cat.flow(name).is_some() || cat.issue_for(name).is_some() {
        return Ok(());
    }
    // A flow close to the name gets the flow's "did you mean" instead.
    let flows: Vec<&str> = cat.flows.iter().map(|f| f.name.as_str()).collect();
    if catalog::closest(name, &flows).is_some() {
        return Ok(());
    }
    // Commands that start with the same letter: a slip, not another word.
    let builtins = cli::builtin_names();
    let names: Vec<&str> = builtins
        .iter()
        .map(String::as_str)
        .filter(|c| c.chars().next() == name.chars().next())
        .collect();
    if let Some(cmd) = catalog::closest(name, &names) {
        return Err(term::hinted(
            &format!("no flow named '{name}', and no such command"),
            &format!("did you mean `auto {cmd}`? (`auto --help` lists the commands, `auto list` the flows)"),
        ));
    }
    Ok(())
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
