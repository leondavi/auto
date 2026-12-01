//! ◆ auto — one command, any agent.
//!
//! Runs predefined AI-agent *flows* (prompts + skills + target files,
//! described in JSON) through Claude Code, Copilot CLI, Gemini CLI, Codex or
//! any template-defined agent CLI.
//!
//! Module map (shared backbone):
//! - [`config`]   — `auto.config.json`, home resolution, defaults
//! - [`settings`] — dotted setting keys shared by `auto config` and the UI
//! - [`catalog`]  — discovery of flows, prompts and skills
//! - [`compose`]  — flow + options → brand-neutral agent requests
//! - [`brands`]   — the `Brand` trait plus one sub-folder per agent CLI
//! - [`runner`]   — dry-run and execution
//! - [`scan`]     — `--scan` detection of installed CLIs
//! - [`ui`]       — the interactive terminal UI
//! - [`commands`], [`term`], [`cli`], [`scaffold`] — command plumbing

mod brands;
mod catalog;
mod cli;
mod commands;
mod compose;
mod config;
mod runner;
mod scaffold;
mod scan;
mod settings;
mod term;
mod ui;

use std::process::ExitCode;

use anyhow::Result;
use clap::Parser;

use cli::{Cli, Command, ConfigAction, ExternalFlow, FlowArgs, ListWhat};
use compose::RunOptions;
use config::Workspace;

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
            term::dim("Run a flow with `auto <flow> --path <file>` · browse and configure with `auto ui` · `auto --help` for more");
            Ok(())
        }
        Some(Command::List { what }) => {
            commands::list(&ws, what);
            Ok(())
        }
        Some(Command::Show { flow }) => commands::show(&ws, &flow),
        Some(Command::Run { flow, args }) => run_flow(&ws, &flow, args),
        Some(Command::Scan { apply }) => commands::scan(&mut ws, apply),
        Some(Command::Ui) => open_ui(ws),
        Some(Command::Config { action }) => commands::config(&mut ws, action),
        Some(Command::Init) => commands::init(&ws),
        Some(Command::Flow(raw)) => {
            let parsed = ExternalFlow::try_parse_from(raw).unwrap_or_else(|e| e.exit());
            // `--home` may also follow the flow name: `auto <flow> --home DIR`.
            if let Some(home) = parsed.home.as_deref() {
                ws = Workspace::load(Some(home))?;
            }
            run_flow(&ws, &parsed.flow, parsed.args)
        }
    }
}

/// Compose and run (or dry-run) one flow.
fn run_flow(ws: &Workspace, name: &str, args: FlowArgs) -> Result<()> {
    commands::check_brand(ws, args.brand.as_deref())?;
    let cat = catalog::Catalog::load(ws);
    let flow = cat.require_flow(name)?;
    let opts = RunOptions {
        paths: args.paths,
        vars: args.vars,
        brand: args.brand,
        model: args.model,
        autonomy: args.autonomy,
        note: args.note,
        passthrough: args.passthrough,
    };
    let plan = compose::plan(ws, &cat, flow, &opts)?;
    if args.dry_run {
        runner::dry_run(ws, &plan)
    } else {
        runner::execute(ws, &plan)
    }
}

/// Open the UI; if the user launched a flow from it, run that flow after the
/// terminal has been restored.
fn open_ui(ws: Workspace) -> Result<()> {
    match ui::run(ws)? {
        Some(launch) => run_flow(&launch.ws, &launch.flow, launch.args),
        None => Ok(()),
    }
}
