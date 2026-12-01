//! Command-line interface definition.
//!
//! `auto <flow>` is the main entry point, so flow names are accepted as
//! "external" subcommands and parsed a second time with [`FlowArgs`].
//! Built-in commands keep their own names; `auto run <flow>` exists for a
//! flow whose name collides with one of them.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::compose::parse_var;
use crate::config::Autonomy;

#[derive(Debug, Parser)]
#[command(
    name = "auto",
    version,
    about = "◆ auto — one command, any agent",
    long_about = "Run predefined AI-agent flows (prompts + skills + target files) through \
                  Claude Code, Copilot CLI, Gemini CLI, Codex or any other agent CLI.",
    after_help = "Examples:\n  \
        auto list                              list flows, prompts and skills\n  \
        auto shape_slide --path deck/intro.md  run a flow on a file\n  \
        auto shape_slide --dry-run             show the exact prompt and command\n  \
        auto --scan                            find installed agent CLIs\n  \
        auto ui                                open the interactive UI",
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    /// Auto home directory (default: $AUTO_HOME or the nearest folder with auto.config.json / flows/).
    #[arg(long, global = true, value_name = "DIR")]
    pub home: Option<PathBuf>,

    /// Scan for installed agent CLIs (same as `auto scan`).
    #[arg(long)]
    pub scan: bool,

    /// List flows, prompts and skills (same as `auto list`).
    #[arg(long)]
    pub list: bool,

    /// Open the interactive UI (same as `auto ui`).
    #[arg(long)]
    pub ui: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// List flows, prompts and/or skills.
    #[command(alias = "ls")]
    List {
        #[arg(value_enum, default_value_t = ListWhat::All)]
        what: ListWhat,
    },
    /// Show a flow's details: prompts, skills, targets and brand.
    Show { flow: String },
    /// Run a flow (use when a flow name collides with a built-in command).
    Run {
        flow: String,
        #[command(flatten)]
        args: FlowArgs,
    },
    /// Detect installed agent CLIs.
    Scan {
        /// Save discovered binary paths and pick an installed default brand if needed.
        #[arg(long)]
        apply: bool,
    },
    /// Open the interactive UI to browse flows and edit settings.
    Ui,
    /// Inspect or change the configuration.
    Config {
        #[command(subcommand)]
        action: Option<ConfigAction>,
    },
    /// Create the flows/prompts/skills folders with a starter example.
    Init,
    /// Run a flow by name: `auto <flow> [--path FILE] ...`
    #[command(external_subcommand)]
    Flow(Vec<String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ListWhat {
    All,
    Flows,
    Prompts,
    Skills,
}

#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    /// Print the effective configuration.
    Show,
    /// Print the config file path.
    Path,
    /// List every setting key with its current value.
    Keys,
    /// Read one setting, e.g. `brands.claude.model`.
    Get { key: String },
    /// Change one setting, e.g. `auto config set default_brand gemini`.
    Set { key: String, value: String },
    /// Restore one setting to its default.
    Unset { key: String },
    /// Restore every setting to its default.
    Reset {
        /// Skip the confirmation prompt.
        #[arg(short, long)]
        yes: bool,
    },
}

/// Options accepted by every flow run.
#[derive(Debug, Clone, Default, Args)]
pub struct FlowArgs {
    /// Target file, directory or glob (repeatable). Replaces the flow's default files.
    #[arg(short, long = "path", value_name = "PATH")]
    pub paths: Vec<String>,

    /// Template variable for prompts, `{{key}}` → value (repeatable).
    #[arg(long = "var", value_name = "KEY=VALUE", value_parser = parse_var)]
    pub vars: Vec<(String, String)>,

    /// Agent brand to use (overrides flow and config).
    #[arg(short, long)]
    pub brand: Option<String>,

    /// Model to use (overrides flow and brand settings).
    #[arg(short, long)]
    pub model: Option<String>,

    /// How much the agent may do without asking.
    #[arg(long, value_parser = parse_autonomy)]
    pub autonomy: Option<Autonomy>,

    /// Extra instruction appended to the prompt.
    #[arg(short, long)]
    pub note: Option<String>,

    /// Print the composed prompt and command without running anything.
    #[arg(long)]
    pub dry_run: bool,

    /// Arguments after `--` are passed straight to the agent CLI.
    #[arg(last = true)]
    pub passthrough: Vec<String>,
}

/// Parser used for `auto <flow> ...` (the external-subcommand form).
#[derive(Debug, Parser)]
#[command(name = "auto <flow>", no_binary_name = true)]
pub struct ExternalFlow {
    pub flow: String,
    /// Auto home directory (also accepted after the flow name).
    #[arg(long, value_name = "DIR")]
    pub home: Option<PathBuf>,
    #[command(flatten)]
    pub args: FlowArgs,
}

fn parse_autonomy(s: &str) -> Result<Autonomy, String> {
    Autonomy::parse(s).ok_or_else(|| "expected plan, edits or full".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_is_well_formed() {
        Cli::command().debug_assert();
        ExternalFlow::command().debug_assert();
    }

    #[test]
    fn external_flow_parses() {
        let cli = Cli::try_parse_from([
            "auto",
            "shape_slide",
            "--path",
            "a.md",
            "-p",
            "b.md",
            "--dry-run",
        ])
        .unwrap();
        let Some(Command::Flow(raw)) = cli.command else {
            panic!("expected flow")
        };
        let parsed = ExternalFlow::try_parse_from(raw).unwrap();
        assert_eq!(parsed.flow, "shape_slide");
        assert_eq!(parsed.args.paths, ["a.md", "b.md"]);
        assert!(parsed.args.dry_run);
    }
}
