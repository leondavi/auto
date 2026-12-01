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
//! - [`scan`]      — `--scan` detection of installed CLIs
//! - [`ui`]        — the interactive terminal UI
//! - [`actions`], [`commands`], [`term`], [`cli`], [`scaffold`] — command plumbing

mod actions;
mod authoring;
mod brands;
mod catalog;
mod cli;
mod commands;
mod compare;
mod compose;
mod config;
mod exec;
mod export;
mod scaffold;
mod scan;
mod settings;
mod term;
mod ui;
mod usage;

use std::process::ExitCode;

use anyhow::Result;
use clap::Parser;

use cli::{Cli, Command, ConfigAction, ExternalFlow, ListWhat};
use config::Workspace;
use export::ExportOptions;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match dispatch(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            term::error(&format!("{err:#}"));
            ExitCode::FAILURE
        }
    }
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
    if scaffold::ensure_user_home(&mut ws)? {
        term::success(&format!(
            "welcome! created your auto home at {} with starter flows",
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
        Some(Command::List { what }) => {
            commands::list(&ws, what);
            Ok(())
        }
        Some(Command::Show { flow }) => commands::show(&ws, &flow),
        Some(Command::Run { flow, args }) => actions::run_flow(&ws, &flow, args),
        Some(Command::Scan { apply }) => commands::scan(&mut ws, apply),
        Some(Command::Ui) => open_ui(ws),
        Some(Command::Config { action }) => commands::config(&mut ws, action),
        Some(Command::Init) => commands::init(&ws),
        Some(Command::Create {
            description,
            name,
            brand,
            yes,
        }) => actions::create(
            &ws,
            &description.join(" "),
            name.as_deref(),
            brand.as_deref(),
            yes,
        ),
        Some(Command::New { name }) => actions::new_flow(&ws, &name),
        Some(Command::Export {
            flows,
            to,
            user,
            out,
            force,
            dry_run,
            json,
        }) => {
            let opts = ExportOptions {
                brands: to,
                user,
                out: actions::cwd_or(out)?,
                force,
                dry_run,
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
            actions::run_flow(&ws, &parsed.flow, parsed.args)
        }
    }
}

/// Open the UI. When the user runs a flow from it, the UI steps aside so
/// the agent's output streams to the normal terminal; afterwards the user
/// can return to the UI (with that flow still selected) or quit.
fn open_ui(mut ws: Workspace) -> Result<()> {
    let mut select: Option<String> = None;
    loop {
        let Some(launch) = ui::run(ws, select.as_deref())? else {
            return Ok(());
        };
        let result = actions::run_flow(&launch.ws, &launch.flow, launch.args);
        if let Err(e) = &result {
            term::error(&format!("{e:#}"));
        }
        if !return_to_ui()? {
            return result;
        }
        ws = launch.ws;
        select = Some(launch.flow);
    }
}

/// Ask whether to go back to the UI after a run (enter = yes, q = quit).
fn return_to_ui() -> Result<bool> {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return Ok(false);
    }
    print!(
        "\n{} press enter to return to auto, or q then enter to quit ",
        term::gold("◆")
    );
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    Ok(!matches!(answer.trim(), "q" | "Q" | "quit"))
}
