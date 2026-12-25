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

mod args;
mod subcommands;

pub use args::*;
pub use subcommands::*;

#[derive(Debug, Parser)]
#[command(
    name = "auto",
    version = env!("AUTO_VERSION"),
    about = "◆ auto — Set the route once. auto drives the distance.",
    long_about = "Launch long AI-agent flows (prompts + skills + target files) with one short \
                  command, through Claude Code, Copilot CLI, Gemini CLI, Codex or any agent CLI.",
    after_help = "Examples:\n  \
        auto ui                                     the easiest start: browse, create, run\n  \
        auto meeting_action_items -p notes.md       run a flow on a file\n  \
        auto polish_docs -p 'docs/*.md' --each -j 4 one run per file, four at a time\n  \
        auto triage --every 15m --times 8 --max-cost 2   run a flow again and again on a timer\n  \
        auto create \"summarize a PR for the changelog\"   let your agent draft a flow\n  \
        auto compare polish_docs -b claude,codex    same flow, several agents, side by side\n  \
        auto export --to claude                     use your flows as Claude Code slash commands\n  \
        auto dashboard                              watch every run live in your browser\n  \
        auto --scan                                 find installed agent CLIs"
)]
pub struct Cli {
    /// Auto home directory (default: $AUTO_HOME, the nearest folder with auto.config.json, else ~/.auto).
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
        /// Machine-readable output (for agents and scripts).
        #[arg(long)]
        json: bool,
    },
    /// Show a flow's details: prompts, skills, targets and brand.
    Show {
        flow: String,
        /// Machine-readable output, including the full prompt and skill texts.
        #[arg(long)]
        json: bool,
    },
    /// Run a flow (use when a flow name collides with a built-in command).
    Run {
        flow: String,
        #[command(flatten)]
        args: FlowArgs,
        #[command(flatten)]
        timer: TimerArgs,
    },
    /// Detect installed agent CLIs.
    Scan {
        /// Save discovered binary paths and pick an installed default brand if needed.
        #[arg(long)]
        apply: bool,
        /// Print what was found as JSON (`kind: "scan"`).
        #[arg(long)]
        json: bool,
    },
    /// Open the interactive UI to browse flows and edit settings.
    Ui,
    /// Inspect or change the configuration.
    Config {
        #[command(subcommand)]
        action: Option<ConfigAction>,
    },
    /// Write the starter flows, prompts and skills into your folders.
    Init,
    /// Describe a flow in plain words; your agent drafts it, you approve it.
    Create {
        /// What the flow should do, e.g. "turn meeting notes into action items".
        #[arg(required = true, num_args = 1.., value_name = "DESCRIPTION")]
        description: Vec<String>,
        /// Flow name (the agent suggests one otherwise).
        #[arg(long)]
        name: Option<String>,
        /// Agent that drafts the flow (default: your default brand).
        #[arg(short, long)]
        brand: Option<String>,
        /// Save without asking for approval.
        #[arg(short, long)]
        yes: bool,
        /// Save into this folder (its flows/, prompts/ and skills/)
        /// instead of the auto home.
        #[arg(long, value_name = "DIR")]
        to: Option<PathBuf>,
    },
    /// Print the guide for AI agents (agent_start_here.md): how an agent
    /// discovers, runs, checks and writes auto flows.
    Guide,
    /// Write an empty flow + prompt to fill in by hand.
    New {
        /// Flow name, e.g. `summarize_pr`.
        name: String,
        /// Save into this folder (its flows/ and prompts/) instead of the
        /// auto home.
        #[arg(long, value_name = "DIR")]
        to: Option<PathBuf>,
    },
    /// Write flows in each agent's own format (slash commands, prompt files,
    /// TOML commands) with their skills, so they also work inside the agents.
    Export {
        /// Flows to export (default: all).
        flows: Vec<String>,
        /// Agents to export for: claude, copilot, gemini, codex or all.
        #[arg(long = "to", value_delimiter = ',', default_value = "all")]
        to: Vec<String>,
        /// Install user-wide (in your home folder) instead of into a project.
        #[arg(long)]
        user: bool,
        /// Project folder to export into (default: current folder).
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// Overwrite files that already exist.
        #[arg(long)]
        force: bool,
        /// Show what would be written.
        #[arg(long)]
        dry_run: bool,
        /// Symlink skill folders to their source instead of copying them.
        #[arg(long)]
        link: bool,
        /// Write nothing; fail if exported files are missing or out of date.
        #[arg(long, conflicts_with_all = ["force", "dry_run"])]
        check: bool,
        /// Print the result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Teach your agents to write auto flows: installs an "auto-flows" skill
    /// into Claude Code, Copilot, Gemini and Codex.
    Teach {
        /// Agents to teach (default: all).
        #[arg(long = "to", value_delimiter = ',', default_value = "all")]
        to: Vec<String>,
        /// Install user-wide (recommended) instead of into a project.
        #[arg(long)]
        user: bool,
        /// Project folder (when not --user; default: current folder).
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// Overwrite an existing skill.
        #[arg(long)]
        force: bool,
    },
    /// KAT (Kinesin-inspired Agent Transport): check a findings packet, or
    /// show what a chain link received.
    Kat {
        #[command(subcommand)]
        action: KatCmd,
    },
    /// Hand work to another agent session (same or another brand), checked
    /// step by step: the source releases a brief, the target accepts it.
    /// Without a subcommand: drive the whole handover (`--to BRAND`).
    ///
    /// An agent handing over its own work: `auto handover new --to BRAND`,
    /// fill the brief yourself, then `auto handover check` until it passes.
    /// The drive (`--to BRAND`) has another agent write the brief from the
    /// repository unless `--source` names the conversation, and opens the
    /// target interactively unless `--task` is given.
    Handover {
        #[command(subcommand)]
        action: Option<HandoverCmd>,
        #[command(flatten)]
        drive: HandoverDrive,
    },
    /// Take over a handover another agent (or person) released. Without a
    /// name: the only one waiting here, or a list to choose from.
    Takeover {
        /// The handover's short name (e.g. amber-otter) or id.
        name: Option<String>,
        /// Print JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Continue a failed or interrupted run, keeping the work that already
    /// succeeded: a flow run's failed units run again, told why they failed
    /// (add --note to say what to do differently); a chain continues from
    /// the link that broke. Without an id: the newest unfinished run started
    /// in this folder (or a folder inside it); a run from another folder
    /// needs its id.
    #[command(
        mut_arg("paths", |a| a.hide(true)),
        mut_arg("each", |a| a.hide(true)),
        mut_arg("batch", |a| a.hide(true)),
        mut_arg("then", |a| a.hide(true))
    )]
    Resume {
        /// The run's id (or a unique start or end of it).
        id: Option<String>,
        /// Start again from link N (1-based) instead of the broken one.
        #[arg(long, value_name = "N")]
        from: Option<usize>,
        /// Keep the handed-over files as they are now (don't restore the
        /// versions the broken link received).
        #[arg(long)]
        as_is: bool,
        /// You fixed the files by hand: check them again without running
        /// an agent (a flow's failed units, or a chain's broken handover).
        #[arg(long, conflicts_with = "from")]
        recheck: bool,
        /// Flow runs: reopen each failed unit's own agent conversation
        /// (Claude: a copy of it), so the agent keeps what it already read.
        #[arg(long = "continue", conflicts_with_all = ["recheck", "from"])]
        continue_conversation: bool,
        /// Resume a run that was already resumed once.
        #[arg(long)]
        again: bool,
        /// Options to change for the resumed run (agent, model, retries,
        /// --var, --max-cost …); the rest come from the original run.
        #[command(flatten)]
        overrides: FlowArgs,
    },
    /// List recorded runs, newest first: id, flow, status, when, where and
    /// cost. Use an id with `auto resume`, `auto note` or the dashboard.
    #[command(after_help = "Examples:\n  \
        auto runs\n  \
        auto runs --here --status error\n  \
        auto runs --json --limit 5")]
    Runs {
        /// Only runs started in this folder (or a folder inside it).
        #[arg(long)]
        here: bool,
        /// Only runs with this status.
        #[arg(long, value_enum, value_name = "STATUS")]
        status: Option<RunStatus>,
        /// Only runs labelled with this tag (`--tag` when they ran).
        #[arg(long, value_name = "NAME")]
        tag: Option<String>,
        /// Only runs of this flow (or chain).
        #[arg(long, value_name = "NAME")]
        flow: Option<String>,
        /// At most this many runs (default 20; 0 = all).
        #[arg(long, value_name = "N", default_value_t = 20)]
        limit: usize,
        /// Print JSON (`kind: "runs"`).
        #[arg(long)]
        json: bool,
    },
    /// Add a note to a run in progress: guidance the agent gets while it
    /// works. Soft (the default): after its next tool call. --now: its next
    /// tool call is refused with the note. --hard: auto stops it and
    /// continues the same conversation with the note. Without a run id: the
    /// run in progress started in this folder.
    #[command(after_help = "Examples:\n  \
        auto note \"use the v2 API, not v1\"\n  \
        auto note 20261203-141502 --now \"stop: don't touch the migrations\"\n  \
        auto note --file docs/intro.md \"keep the intro under 100 words\"\n  \
        auto note --list")]
    Note {
        /// The run's id (or a unique start or end of it), then the note.
        #[arg(value_name = "RUN] [TEXT", num_args = 0..=2)]
        args: Vec<String>,
        /// Refuse the agent's next tool call, with the note as the reason.
        #[arg(long, conflicts_with = "hard")]
        now: bool,
        /// Stop the agent and continue its conversation with the note (for
        /// an agent stuck in one long step; the conversation is sent again).
        #[arg(long)]
        hard: bool,
        /// Only for the unit working on this file (an --each run).
        #[arg(long, value_name = "PATH")]
        file: Option<String>,
        /// Don't ask before --hard stops the agent.
        #[arg(short, long)]
        yes: bool,
        /// Show the run's notes: their status, and where and how each went.
        #[arg(long, conflicts_with_all = ["now", "hard", "file"])]
        list: bool,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Open the web dashboard: every run (running, done, error,
    /// interrupted), live in your browser.
    #[command(alias = "web")]
    Dashboard {
        /// Port on 127.0.0.1 (default 7410; 0 = any free port).
        #[arg(long)]
        port: Option<u16>,
        /// Print the URL without opening a browser.
        #[arg(long)]
        no_open: bool,
        /// Keep it running in the background (up to 4 hours, even after
        /// this terminal closes) without asking.
        #[arg(long, conflicts_with_all = ["foreground", "stop", "status"])]
        background: bool,
        /// Serve in this terminal until Ctrl+C, without asking.
        #[arg(long, conflicts_with_all = ["stop", "status"])]
        foreground: bool,
        /// Stop the background dashboard of this auto home.
        #[arg(long, conflicts_with = "status")]
        stop: bool,
        /// Is a background dashboard running? Where, and for how long?
        #[arg(long)]
        status: bool,
        /// Internal: the background dashboard process itself.
        #[arg(long, hide = true)]
        serve_background: bool,
    },
    /// Run one flow on several agents side by side and compare quality,
    /// cost and time. Each agent works on its own copy of the files.
    Compare {
        flow: String,
        /// Agents to compare, e.g. `claude,gemini,codex`.
        #[arg(short, long, value_delimiter = ',', required = true)]
        brands: Vec<String>,
        /// Target file, folder or glob (repeatable).
        #[arg(short, long = "path", value_name = "PATH")]
        paths: Vec<String>,
        /// Template variable for prompts (repeatable).
        #[arg(long = "var", value_name = "KEY=VALUE", value_parser = parse_var)]
        vars: Vec<(String, String)>,
        /// Shell command each result must pass (tests, lint…).
        #[arg(long)]
        check: Option<String>,
        /// Agent that scores every result 1–10 (e.g. `claude`).
        #[arg(long)]
        judge: Option<String>,
        /// Kill an agent step after this many seconds (at least 1).
        #[arg(long, value_name = "SECS", value_parser = clap::value_parser!(u64).range(1..))]
        timeout: Option<u64>,
        /// Keep the per-agent results here (default: ./auto-compare/<flow>-<time>).
        #[arg(long, value_name = "DIR")]
        keep: Option<PathBuf>,
        /// Stop starting agent steps once the comparison (every agent and
        /// the judge) has spent this many US dollars; default: the flow's
        /// `max_cost`. Without a terminal the run stops at the cap.
        #[arg(long, value_name = "USD", value_parser = parse_usd)]
        max_cost: Option<f64>,
        /// Print each agent's plan (prompt and command) and run nothing.
        #[arg(long)]
        dry_run: bool,
        /// Label this run (repeatable, or comma-separated).
        #[arg(long = "tag", value_name = "NAME", value_delimiter = ',', value_parser = parse_tag)]
        tags: Vec<String>,
        /// Print the comparison as JSON.
        #[arg(long)]
        json: bool,
        /// Write the comparison JSON to a file.
        #[arg(long, value_name = "FILE")]
        report: Option<PathBuf>,
        /// Append a Markdown table to a file (e.g. $GITHUB_STEP_SUMMARY).
        #[arg(long, value_name = "FILE")]
        markdown: Option<PathBuf>,
    },
    /// Timers: see, wait for, stop or flush flows that run on a timer
    /// (start one with `auto <flow> --every 15m --times 4 --max-cost 2`).
    #[command(after_help = "Examples:\n  \
        auto triage --every 15m --times 8 --max-cost 2 --until 'test -f DONE'\n  \
        auto timer list\n  \
        auto timer status triage --json\n  \
        auto timer wait <id> --next\n  \
        auto timer stop <id>\n  \
        auto timer flush")]
    Timer {
        #[command(subcommand)]
        action: TimerCmd,
    },
    /// Run a flow by name: `auto <flow> [--path FILE] ...`
    #[command(external_subcommand)]
    Flow(Vec<String>),
}

/// A run's status, for `auto runs --status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RunStatus {
    Running,
    Done,
    Error,
    Interrupted,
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

// The parser of `auto <flow> …`, the external-subcommand form. Its doc
// text is the help users see, so it is set with `about` below.
#[derive(Debug, Parser)]
#[command(
    name = "auto",
    no_binary_name = true,
    about = "Run a flow: its prompts and skills, handed to an agent CLI, on the targets you give.",
    override_usage = "auto <FLOW> [OPTIONS] [-- <AGENT CLI ARGS>...]",
    after_help = "Examples:\n  \
        auto <flow> -p notes.md --dry-run       preview the exact prompt and command\n  \
        auto <flow> -p 'docs/*.md' --each -j 4  one run per file, four at a time\n  \
        auto <flow> -p notes.md --json          run it; a JSON report on stdout\n\n\
        `auto show <flow>` lists a flow's variables, targets and checks."
)]
pub struct ExternalFlow {
    /// The flow to run (`auto list` shows them).
    pub flow: String,
    /// Words after the flow name that aren't options: refused with a hint
    /// (targets go after -p).
    #[arg(hide = true, value_name = "WORD")]
    pub stray: Vec<String>,
    /// Auto home directory (also accepted after the flow name).
    #[arg(long, value_name = "DIR")]
    pub home: Option<PathBuf>,
    #[command(flatten)]
    pub args: FlowArgs,
    #[command(flatten)]
    pub timer: TimerArgs,
}

/// auto's built-in command names and their aliases (`list`, `ls`, …,
/// `help`), read from the command definition so they never drift.
pub fn builtin_names() -> Vec<String> {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(read_builtin_names).clone()
}

fn read_builtin_names() -> Vec<String> {
    use clap::CommandFactory;
    let cmd = Cli::command();
    let mut names: Vec<String> = cmd
        .get_subcommands()
        .flat_map(|c| {
            std::iter::once(c.get_name().to_string()).chain(c.get_all_aliases().map(str::to_string))
        })
        .collect();
    names.push("help".into());
    names.sort();
    names.dedup();
    names
}

/// Is `name` a built-in command (or alias)? A flow of that name runs only
/// as `auto run <name>`.
pub fn is_builtin(name: &str) -> bool {
    builtin_names().iter().any(|n| n == name)
}

/// How to run flow `name` from the command line.
pub fn run_command(name: &str) -> String {
    if is_builtin(name) {
        format!("auto run {name}")
    } else {
        format!("auto {name}")
    }
}

impl Cli {
    /// Did the user ask for JSON on stdout? Then an error is printed as
    /// one `{"kind": "error", …}` object there too.
    pub fn wants_json(&self) -> bool {
        use HandoverCmd as H;
        let Some(cmd) = &self.command else {
            return false;
        };
        match cmd {
            Command::List { json, .. }
            | Command::Show { json, .. }
            | Command::Export { json, .. }
            | Command::Takeover { json, .. }
            | Command::Note { json, .. }
            | Command::Compare { json, .. }
            | Command::Scan { json, .. }
            | Command::Runs { json, .. } => *json,
            Command::Run { args, .. } => args.json,
            Command::Resume { overrides, .. } => overrides.json,
            Command::Kat { action } => match action {
                KatCmd::Check { json, .. } | KatCmd::Show { json, .. } => *json,
            },
            Command::Timer { action } => match action {
                TimerCmd::List { json, .. }
                | TimerCmd::Status { json, .. }
                | TimerCmd::Show { json, .. }
                | TimerCmd::Wait { json, .. }
                | TimerCmd::Stop { json, .. }
                | TimerCmd::Pause { json, .. }
                | TimerCmd::Resume { json, .. }
                | TimerCmd::Flush { json, .. } => *json,
                TimerCmd::Serve { .. } => false,
            },
            Command::Handover { action, drive } => match action {
                Some(H::New { json, .. })
                | Some(H::Check { json, .. })
                | Some(H::Status { json, .. })
                | Some(H::Next { json, .. }) => *json,
                Some(H::Cancel { .. } | H::Detach { .. }) => false,
                None => drive.json,
            },
            Command::Flow(raw) => ExternalFlow::try_parse_from(raw).is_ok_and(|f| f.args.json),
            _ => false,
        }
    }
}

/// `auto note`'s positional words: `[RUN] TEXT`, or `[RUN]` with --list.
pub fn note_options(
    args: Vec<String>,
    now: bool,
    hard: bool,
    file: Option<String>,
    yes: bool,
    list: bool,
    json: bool,
) -> anyhow::Result<crate::notes::command::NoteOptions> {
    use crate::notes::Level;
    let mut args = args.into_iter();
    let (run, text) = match (list, args.len()) {
        (true, 0) => (None, None),
        (true, 1) => (args.next(), None),
        (true, _) => anyhow::bail!("--list takes at most a run id"),
        (false, 0) => anyhow::bail!("say what the note is: auto note [RUN] \"text\""),
        (false, 1) => (None, args.next()),
        (false, _) => (args.next(), args.next()),
    };
    Ok(crate::notes::command::NoteOptions {
        run,
        text,
        level: match (now, hard) {
            (true, _) => Level::Now,
            (_, true) => Level::Hard,
            _ => Level::Soft,
        },
        file,
        yes,
        list,
        json,
    })
}

fn parse_tag(s: &str) -> Result<String, String> {
    let t = s.trim();
    if crate::history::valid_tag(t) {
        Ok(t.to_string())
    } else {
        Err("a tag is 1–40 letters, digits or - _ . / : @ +".into())
    }
}

fn parse_usd(s: &str) -> Result<f64, String> {
    s.trim()
        .trim_start_matches('$')
        .parse::<f64>()
        .ok()
        .filter(|v| *v > 0.0 && v.is_finite())
        .ok_or_else(|| "expected an amount in US dollars, e.g. 2.50".to_string())
}

fn parse_duration(s: &str) -> Result<u64, String> {
    crate::timer::duration::parse(s)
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
    fn global_home_before_builtin_subcommand() {
        let cli = Cli::try_parse_from([
            "auto", "--home", "/x", "create", "make", "a", "flow", "--yes",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Create { yes: true, .. })
        ));
        assert_eq!(cli.home.as_deref(), Some(std::path::Path::new("/x")));
    }

    #[test]
    fn dashboard_parses() {
        let cli = Cli::try_parse_from(["auto", "dashboard", "--port", "0", "--no-open"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Dashboard {
                port: Some(0),
                no_open: true,
                ..
            })
        ));
        assert!(matches!(
            Cli::try_parse_from(["auto", "web"]).unwrap().command,
            Some(Command::Dashboard { .. })
        ));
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
