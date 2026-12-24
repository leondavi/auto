//! The subcommands of `auto kat`, `auto timer` and `auto handover`.

use super::*;

/// `auto kat <action>`.
#[derive(Debug, Subcommand)]
pub enum KatCmd {
    /// Run the gate on a packet: a JSON file, or a saved agent reply that
    /// ends with a ```kat block. Exit status 1 when it is refused.
    Check {
        file: PathBuf,
        /// A folder evidence may come from (repeatable; default: the current
        /// folder). Relative paths in the packet start at the first one.
        #[arg(long, value_name = "DIR")]
        root: Vec<PathBuf>,
        /// The packet's budget in bytes (default 12288).
        #[arg(long, value_name = "N")]
        max_bytes: Option<usize>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// A saved packet (a chain link's kat.json) looked at again now, and
    /// the exact section the next link receives.
    Show {
        file: PathBuf,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
}

/// `auto timer <action>`.
#[derive(Debug, Subcommand)]
pub enum TimerCmd {
    /// This folder's timers, active and ended (with why they ended).
    #[command(alias = "ls")]
    List {
        /// Every folder's timers.
        #[arg(long)]
        all: bool,
        /// Only active timers.
        #[arg(long, conflicts_with = "ended")]
        active: bool,
        /// Only ended timers.
        #[arg(long)]
        ended: bool,
        /// Print JSON (with the flush log).
        #[arg(long)]
        json: bool,
    },
    /// How the timers of a flow (or one timer, by id) are doing: runs done,
    /// passed, failed, timed out and left; time and money left; the next
    /// run; how each ended. Without a name: every timer of this folder.
    Status {
        /// A flow's name, or a timer's id (or a unique start or end of it).
        name: Option<String>,
        /// Every folder's timers.
        #[arg(long)]
        all: bool,
        /// Every ended timer too (default: only the newest ended one of
        /// each flow).
        #[arg(long)]
        ended: bool,
        /// Print JSON (`kind: "timer_status"`).
        #[arg(long)]
        json: bool,
    },
    /// One timer: its schedule, runs, spend, and how it ended.
    Show {
        /// The timer's id (or a unique start or end of it).
        id: String,
        /// Print the timer's record as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Wait until the timer ends (exit 0 when it ended as planned, 1
    /// otherwise, 2 on --timeout).
    Wait {
        id: String,
        /// Return after its next run instead (a tick `--if` skipped doesn't
        /// count): exit 0 when the new runs passed, 1 when one failed, 3 when
        /// the timer ended without a new run.
        #[arg(long)]
        next: bool,
        /// With --next: the caller has seen N runs already (pass the `seen`
        /// the last wait printed), so no run is missed between waits.
        #[arg(long, value_name = "N")]
        after: Option<usize>,
        /// Give up after this many seconds.
        #[arg(long, value_name = "SECS")]
        timeout: Option<u64>,
        /// Print JSON (`kind: "timer_wait"`, with `exit`, `new_runs`, `seen`).
        #[arg(long)]
        json: bool,
    },
    /// Stop a timer after its current run. A timer of another folder
    /// needs the user's confirmation in a terminal.
    Stop {
        id: String,
        /// Interrupt the run in progress (it can be resumed with `auto resume`).
        #[arg(long)]
        now: bool,
        /// Print the timer's summary as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Pause a timer: no run starts (a run in progress finishes) until it
    /// is resumed. Its lifetime keeps counting. Same permission as stop.
    Pause {
        id: String,
        /// Print the timer's summary as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Resume a paused timer (a run due meanwhile starts at once).
    Resume {
        id: String,
        /// Print the timer's summary as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Stop every active timer started in this folder (--all: everywhere).
    /// The user confirms in a terminal; the timers stay listed as flushed.
    Flush {
        #[arg(long)]
        all: bool,
        /// Interrupt runs in progress.
        #[arg(long)]
        now: bool,
        /// Print JSON (`kind: "flush"`).
        #[arg(long)]
        json: bool,
    },
    /// Internal: the timer process itself.
    #[command(hide = true)]
    Serve { id: String },
}

/// `auto handover <action>`.
#[derive(Debug, Subcommand)]
pub enum HandoverCmd {
    /// Start a handover: writes the brief template (git facts pre-filled).
    New {
        /// The agent that will take over (claude, codex, gemini, copilot).
        #[arg(long)]
        to: Option<String>,
        /// Compare the work against this commit (where you started).
        #[arg(long, value_name = "SHA")]
        since: Option<String>,
        /// Print the handover's summary as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Validate the current stage; passing releases (source) or accepts (target).
    Check {
        /// The handover's short name or id (default: the open one here).
        #[arg(value_name = "ID")]
        name: Option<String>,
        /// Same as the positional ID.
        #[arg(long, conflicts_with = "name")]
        id: Option<String>,
        /// released or accepted (default: the next one).
        #[arg(long)]
        stage: Option<String>,
        /// Also run the brief's "How to verify" commands that are allow-listed.
        #[arg(long)]
        run: bool,
        /// Commands auto may run with --run (glob, repeatable).
        #[arg(long = "allow", value_name = "PATTERN")]
        allow: Vec<String>,
        /// Require a clean tree (everything committed).
        #[arg(long)]
        require_commit: bool,
        /// Settle open questions without answers (a person's decision).
        #[arg(long)]
        waive: bool,
        /// Print the handover's summary as JSON (with `ok`).
        #[arg(long)]
        json: bool,
    },
    /// Show every step of a handover (or all handovers here).
    Status {
        /// The handover's short name or id (default: the open one here).
        #[arg(value_name = "ID")]
        name: Option<String>,
        /// Same as the positional ID.
        #[arg(long, conflicts_with = "name")]
        id: Option<String>,
        /// Every handover in this repository.
        #[arg(long)]
        all: bool,
        /// Print JSON (a list of handover summaries).
        #[arg(long)]
        json: bool,
    },
    /// Print what to do next — for the agent or person running it.
    Next {
        /// The handover's short name or id (default: the open one here).
        #[arg(value_name = "ID")]
        name: Option<String>,
        /// Same as the positional ID.
        #[arg(long, conflicts_with = "name")]
        id: Option<String>,
        /// source or target (default: decided by the stage).
        #[arg(long = "as", value_name = "SIDE")]
        side: Option<String>,
        /// Print JSON (`id`, `stage`, `role`, `steps`).
        #[arg(long)]
        json: bool,
    },
    /// Cancel a handover.
    Cancel {
        /// The handover's short name or id.
        #[arg(value_name = "ID", required_unless_present = "id")]
        name: Option<String>,
        /// Same as the positional ID.
        #[arg(long, conflicts_with = "name")]
        id: Option<String>,
    },
    /// Start a long job detached from your session, so it survives the
    /// handover. Prints the block for the brief.
    Detach {
        /// A short name for the job (the brief and its log file use it).
        #[arg(long)]
        name: String,
        /// Log file (default .auto/logs/NAME.log).
        #[arg(long)]
        log: Option<String>,
        /// The command to start, after `--` (e.g. `-- python train.py`).
        #[arg(last = true, required = true, value_name = "COMMAND")]
        command: Vec<String>,
    },
}

/// `auto handover --to BRAND …`: run the protocol's steps for you.
#[derive(Debug, Clone, Args, Default)]
pub struct HandoverDrive {
    /// The agent that takes over.
    #[arg(long, value_name = "BRAND")]
    pub to: Option<String>,
    /// The conversation that hands over: `claude:<session-id>` or `claude:last`
    /// (a fork of it writes the brief; the original is not touched).
    #[arg(long, value_name = "BRAND:ID")]
    pub source: Option<String>,
    /// Compare the work against this commit.
    #[arg(long, value_name = "SHA")]
    pub since: Option<String>,
    /// Who writes the brief when the source can't (default: the target).
    #[arg(long, value_name = "BRAND")]
    pub writer: Option<String>,
    /// Run the target headless with this task (default: open it interactively).
    #[arg(long, value_name = "TEXT")]
    pub task: Option<String>,
    /// Continue this handover (default: the only open one here).
    #[arg(long)]
    pub id: Option<String>,
    /// Allow resuming a source that can't fork (its conversation gets one more turn).
    #[arg(long)]
    pub append_ok: bool,
    /// Cap each agent run of the handover (the brief's writer, a headless
    /// target), in US dollars.
    #[arg(long, value_name = "USD", value_parser = parse_usd)]
    pub max_cost: Option<f64>,
    /// Stop at the --max-cost cap instead of asking to raise it. (The
    /// drive prints no JSON report: read `auto handover status --json`.)
    #[arg(long)]
    pub json: bool,
}
