//! Options shared by every way to run a flow (`FlowArgs`) and the timer
//! options (`TimerArgs`).

use super::*;

/// Options accepted by every flow run.
#[derive(Debug, Clone, Default, Args)]
pub struct FlowArgs {
    /// Target file, directory or glob (repeatable). Replaces the flow's default files.
    #[arg(short, long = "path", value_name = "PATH")]
    pub paths: Vec<String>,

    /// Template variable for prompts, `{{key}}` → value (repeatable).
    #[arg(long = "var", value_name = "KEY=VALUE", value_parser = parse_var)]
    pub vars: Vec<(String, String)>,

    /// A saved chain's own variable defaults (not a flag): filled in for
    /// each link like a flow's defaults, where `--var` values are literal.
    #[arg(skip)]
    pub var_defaults: Vec<crate::compose::VarDefault>,

    /// Agent brand to use (overrides flow and config).
    #[arg(short, long)]
    pub brand: Option<String>,

    /// Model to use (overrides flow and brand settings).
    #[arg(short, long)]
    pub model: Option<String>,

    /// How much the agent may do without asking: plan (read-only), edits
    /// (the default) or full (any tool).
    #[arg(long, value_name = "plan|edits|full", value_parser = parse_autonomy)]
    pub autonomy: Option<Autonomy>,

    /// Extra instruction appended to the prompt.
    #[arg(short, long)]
    pub note: Option<String>,

    /// Print the composed prompt and command without running anything.
    #[arg(long)]
    pub dry_run: bool,

    /// Run the flow once per target file instead of once for all.
    #[arg(long, help_heading = "Automation")]
    pub each: bool,

    /// Like --each, but give each agent up to N files: fewer agents, each
    /// started once (the flow's prompt must use {{files}}, not {{path}}).
    #[arg(long, value_name = "N", help_heading = "Automation", value_parser = clap::value_parser!(u32).range(1..))]
    pub batch: Option<u32>,

    /// Run up to N units in parallel (with --each; default 1).
    #[arg(short = 'j', long, value_name = "N", help_heading = "Automation")]
    pub jobs: Option<usize>,

    /// Retry a failed run N times (exponential back-off).
    #[arg(long, value_name = "N", help_heading = "Automation")]
    pub retries: Option<u32>,

    /// Agents to fall back to, in order, when the main one fails.
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "BRANDS",
        help_heading = "Automation"
    )]
    pub fallback: Vec<String>,

    /// Kill an agent step after this many seconds (at least 1; the check
    /// gets the same limit).
    #[arg(long, value_name = "SECS", help_heading = "Automation", value_parser = clap::value_parser!(u64).range(1..))]
    pub timeout: Option<u64>,

    /// Shell command that must succeed afterwards (tests, lint…), in
    /// addition to the flow's own `check`; a failure counts as a failed run.
    #[arg(long, value_name = "CMD", help_heading = "Automation")]
    pub check: Option<String>,

    /// Print a JSON report on stdout (agent output is captured, not streamed).
    #[arg(long, help_heading = "Automation")]
    pub json: bool,

    /// Write the JSON report to a file.
    #[arg(long, value_name = "FILE", help_heading = "Automation")]
    pub report: Option<PathBuf>,

    /// Append a Markdown summary to a file (e.g. $GITHUB_STEP_SUMMARY).
    #[arg(long, value_name = "FILE", help_heading = "Automation")]
    pub markdown: Option<PathBuf>,

    /// Stop before the next agent step once this run has spent this many
    /// US dollars (as reported by the agent). In a terminal auto asks
    /// whether to raise the cap instead. No cap, no limit.
    #[arg(long, value_name = "USD", value_parser = parse_usd, help_heading = "Automation")]
    pub max_cost: Option<f64>,

    /// With a cap: how much to offer to raise it by when it's reached
    /// (default: the cap again).
    #[arg(long, value_name = "USD", value_parser = parse_usd, help_heading = "Automation")]
    pub raise_cost: Option<f64>,

    /// Label this run (repeatable, or comma-separated), e.g. `--tag weekly`.
    /// Tags show on the dashboard, where you can filter by them.
    #[arg(long = "tag", value_name = "NAME", value_delimiter = ',', value_parser = parse_tag, help_heading = "Automation")]
    pub tags: Vec<String>,

    /// Then run this flow on what the previous one handed over (its
    /// outputs, or the same files); repeatable. This makes a chain: auto
    /// checks every handover and stops at the first broken link.
    #[arg(long = "then", value_name = "FLOW", help_heading = "Automation")]
    pub then: Vec<String>,

    /// Extra folder the agent may use (repeatable, or comma-separated),
    /// e.g. a log folder. Each agent gets its own flag for it. Relative to
    /// where you run auto. Also accepted as `--add-dir` and
    /// `--include-directories`.
    #[arg(
        long = "dir",
        visible_alias = "add-dir",
        visible_alias = "include-directories",
        value_name = "DIR",
        value_delimiter = ','
    )]
    pub dirs: Vec<String>,

    /// Extra folder the agent may read but must not change (repeatable,
    /// or comma-separated), e.g. reference data. Agents that can enforce
    /// this do; for the others auto warns and only tells the agent.
    #[arg(long = "read-dir", value_name = "DIR", value_delimiter = ',')]
    pub read_dirs: Vec<String>,

    /// Arguments after `--` are passed straight to the agent CLI (the
    /// main agent's: a fallback agent doesn't get them).
    #[arg(last = true)]
    pub passthrough: Vec<String>,
}

impl FlowArgs {
    /// Units to run in parallel: `--jobs`, else one at a time. (`jobs` is
    /// `None` when not given, so `auto resume -j 1` can override a run
    /// started with `-j 4`.)
    pub fn jobs(&self) -> usize {
        self.jobs.unwrap_or(1).max(1)
    }

    /// One unit per file, or per group of files (`--batch`).
    pub fn per_unit(&self) -> bool {
        self.each || self.batch.is_some()
    }
}

/// Options that make a flow run a timer (`auto <flow> --every 15m …`).
/// Kept apart from [`FlowArgs`], which `auto resume` shares: a resume
/// never starts a timer. `--max-cost` stays in `FlowArgs`; with a timer it
/// is the cap of all its runs.
#[derive(Debug, Clone, Default, Args)]
pub struct TimerArgs {
    /// Start a timer instead of one run: run the flow again after this
    /// long (e.g. 15m), counted from the end of each run. With --times,
    /// --for, --until, --if; needs --max-cost (the whole timer's cap).
    #[arg(long, value_name = "DUR", value_parser = parse_duration, help_heading = "Timer")]
    pub every: Option<u64>,

    /// Timer: wait this long before the first run (e.g. 30m).
    #[arg(long, value_name = "DUR", value_parser = parse_duration, help_heading = "Timer")]
    pub delay: Option<u64>,

    /// Timer: the most runs it makes (default 1).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..), help_heading = "Timer")]
    pub times: Option<u32>,

    /// Timer: its lifetime (default: enough for every run plus an hour;
    /// at most 24h).
    #[arg(long = "for", value_name = "DUR", value_parser = parse_duration, help_heading = "Timer")]
    pub lifetime: Option<u64>,

    /// Timer: end it early once this command passes (checked before every
    /// tick and right after each run).
    #[arg(long, value_name = "CMD", help_heading = "Timer")]
    pub until: Option<String>,

    /// Timer: at each tick, run the flow only if this command passes
    /// (otherwise no agent starts; the tick doesn't count as a run).
    #[arg(long = "if", value_name = "CMD", help_heading = "Timer")]
    pub if_cmd: Option<String>,

    /// Timer: stop after this many failed runs in a row (default 2).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..), help_heading = "Timer")]
    pub max_failures: Option<u32>,

    /// Timer: approve it without a terminal (the user agreed to the
    /// preview, which --dry-run prints). Not enough for `full` autonomy or
    /// agent CLI arguments after `--`.
    #[arg(short = 'y', long, help_heading = "Timer")]
    pub yes: bool,
}

impl TimerArgs {
    /// The run asks for a timer (`--every` or `--delay`).
    pub fn requested(&self) -> bool {
        self.every.is_some() || self.delay.is_some()
    }
}
