//! Agent brands: the adapters that turn a brand-neutral [`AgentRequest`] into
//! a concrete command line for a specific agent CLI.
//!
//! The shared backbone (catalog, composition, runner, scan, UI) only ever
//! talks to the [`Brand`] trait. Each built-in brand lives in its own
//! sub-module with its CLI-specific flags; user-defined brands from the
//! config are handled by the template-driven [`custom::CustomAdapter`].

pub mod claude;
pub mod codex;
pub mod copilot;
pub mod custom;
pub mod gemini;
pub mod session;

use std::path::PathBuf;

use crate::config::{Autonomy, BrandSettings, Config};
use crate::export::{CommandDoc, NativeFile, NativeLayout};
use crate::usage::{self, Parsed};

/// Everything an agent needs to perform one step of a flow, independent of
/// which CLI will run it.
#[derive(Debug, Clone, Default)]
pub struct AgentRequest {
    /// Skill instructions, delivered as a system prompt where supported.
    pub system: Option<String>,
    /// The same instructions written to a file by the runner, for CLIs that
    /// read a system prompt from a file (keeps them off the command line).
    pub system_file: Option<PathBuf>,
    /// The task prompt.
    pub prompt: String,
    /// Directories the agent should be allowed to read (skill resources).
    pub add_dirs: Vec<PathBuf>,
    /// Folders the agent may read but must not change. Each brand enforces
    /// this as far as its CLI allows ([`Brand::read_only_gap`]).
    pub read_only_dirs: Vec<PathBuf>,
    /// Model override (flow → CLI flag → brand settings).
    pub model: Option<String>,
    pub autonomy: Autonomy,
    /// Extra arguments from the flow and the brand settings.
    pub extra_args: Vec<String>,
    /// Ask the CLI for machine-readable output (JSON) so auto can report
    /// tokens and cost. Only honoured by brands that support it.
    pub structured: bool,
    /// Extra shell commands the agent may run without asking (glob-style
    /// patterns such as `python3 *check.py *`); mapped per brand.
    pub allow_commands: Vec<String>,
    /// The only tools the agent may load (flow `tools`); `None`: all of
    /// them. Only brands that [`Brand::narrows_tools`] honour it.
    pub tools: Option<Vec<crate::catalog::Tool>>,
    /// The run's target files (absolute), for CLIs that take them as
    /// arguments (custom brands: `{targets}`, `{path}`).
    pub targets: Vec<PathBuf>,
    /// Which conversation to run in (new, a chosen id, resumed, forked).
    pub session: session::Session,
    /// What is left of the run's cost cap (`--max-cost`), for CLIs that can
    /// stop themselves there (Claude Code's `--max-budget-usd`), so a cap
    /// holds inside a step too. Others ignore it: auto checks the cap
    /// before every step.
    pub max_budget_usd: Option<f64>,
    /// In a chain, the tools to load instead of `tools` so every link
    /// starts with the same tool definitions (prompt-cache reuse); the ones
    /// past `tools` are refused, not removed. Set only when that can be
    /// enforced (see [`crate::compose::shared_tools`]); only Claude Code
    /// uses it.
    pub shared_tools: Option<Vec<crate::catalog::Tool>>,
    /// The folder the agent runs in, for settings a CLI reads from there
    /// (Claude Code's project settings). `None`: where auto runs.
    pub workdir: Option<PathBuf>,
}

/// How a step's error starts when the agent's CLI refused to start in its
/// folder ([`Brand::refused_to_start`]): a setup problem, not the task, so
/// the step is not retried with that agent (a fallback agent may still run).
pub const CANT_START: &str = "the agent's CLI refused to start here";

/// A command pattern's words from its program on (leading `NAME=value`
/// environment settings skipped: `GAME_SMOKE=1 godot *` → `godot`, `*`).
pub(crate) fn command_words(pattern: &str) -> impl Iterator<Item = &str> {
    pattern.split_whitespace().skip_while(|w| is_assignment(w))
}

/// Does a word of a command pattern match more than itself (`*`, `?`, `[`)?
pub(crate) fn is_glob(word: &str) -> bool {
    word.contains(['*', '?', '['])
}

/// Are the words after a command's matched part nothing, or one `*` (any
/// arguments)? Then a rule on that part allows what the pattern allows.
pub(crate) fn only_any(rest: &[&str]) -> bool {
    matches!(rest, [] | ["*"])
}

/// `NAME=value` (a shell variable set for one command).
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

impl AgentRequest {
    /// System text and prompt merged into one message, for CLIs that have no
    /// separate system-prompt flag.
    pub fn full_prompt(&self) -> String {
        match &self.system {
            Some(sys) if !sys.trim().is_empty() => format!("{sys}\n\n---\n\n{}", self.prompt),
            _ => self.prompt.clone(),
        }
    }
}

/// What a brand produces for one request: arguments plus the text to feed
/// on stdin. Prompts travel on stdin so that no multi-line or huge argument
/// ever reaches the command line — that would break Windows `.cmd` shims
/// (npm installs) and hit per-argument size limits on Linux.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spec {
    pub args: Vec<String>,
    pub stdin: Option<String>,
    /// Environment settings for the agent's CLI (on top of auto's own).
    pub env: Vec<(String, String)>,
}

/// A ready-to-spawn command.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Invocation {
    pub program: String,
    pub args: Vec<String>,
    pub stdin: Option<String>,
    /// Environment settings the brand gives its CLI.
    pub env: Vec<(String, String)>,
}

impl Invocation {
    /// Shell-like rendering for `--dry-run`, eliding long arguments.
    pub fn display(&self, max_arg: usize) -> String {
        let mut out = match &self.stdin {
            Some(text) => format!("<prompt on stdin: {} chars> | ", text.chars().count()),
            None => String::new(),
        };
        for (k, v) in &self.env {
            out.push_str(&format!("{k}={} ", shell_quote(v)));
        }
        out.push_str(&shell_quote(&self.program));
        for arg in &self.args {
            out.push(' ');
            if arg.chars().count() > max_arg {
                let head: String = arg.chars().take(max_arg).collect();
                out.push_str(&shell_quote(&format!(
                    "{head}… [{} chars]",
                    arg.chars().count()
                )));
            } else {
                out.push_str(&shell_quote(arg));
            }
        }
        out
    }
}

fn shell_quote(s: &str) -> String {
    let safe = !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:@+,".contains(c));
    if safe {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// An adapter for one agent CLI.
pub trait Brand: Send + Sync {
    /// Stable identifier used in config and `--brand`.
    fn id(&self) -> &str;
    /// Human-friendly name.
    fn display_name(&self) -> &str;
    /// Binary name looked up on `PATH` when no override is configured.
    fn default_binary(&self) -> &str;
    /// Arguments that print the CLI's version.
    fn version_args(&self) -> Vec<String> {
        vec!["--version".into()]
    }
    /// Build the arguments (without the program) and stdin for `req`.
    fn build(&self, req: &AgentRequest) -> Spec;
    /// Whether this brand is the built-in template brand (custom).
    /// Can this CLI be given `dir` as an extra folder? (Gemini takes a
    /// comma-separated list, so a folder with a comma in its name would be
    /// split into two different paths.)
    fn can_share(&self, _dir: &std::path::Path) -> bool {
        true
    }

    /// Can this CLI keep `dir` (one of `req.read_only_dirs`) read-only while
    /// the agent works in `workdir`? `None` when it does; otherwise why
    /// not, in a few words, for the warning. Brands must not claim more
    /// than their CLI enforces.
    fn read_only_gap(
        &self,
        _dir: &std::path::Path,
        _req: &AgentRequest,
        _workdir: &std::path::Path,
    ) -> Option<String> {
        Some(format!(
            "{} has no setting that keeps a folder read-only",
            self.display_name()
        ))
    }

    /// Can this CLI be limited to a flow's `tools`? Brands without such a
    /// setting load their full tool set, and auto warns.
    fn narrows_tools(&self) -> bool {
        false
    }

    /// Does this CLI take `allow_commands` as the commands it may run, and
    /// refuse the rest under `edits` (a headless run can't approve them)?
    /// Then the prompt lists them, and they are what can reach a read-only
    /// folder past its file-edit rules.
    fn reads_allow_commands(&self) -> bool {
        false
    }

    /// Can this CLI allow exactly the commands `pattern` (an
    /// `allow_commands` entry) matches, under `autonomy`? `None` when it
    /// can, or when autonomy makes the list moot (`plan` gets none, `full`
    /// runs anything); otherwise what it does instead, in a few words, for
    /// the warning. Brands must not claim more than their CLI matches.
    fn command_rule_gap(&self, _pattern: &str, autonomy: Autonomy) -> Option<String> {
        (autonomy == Autonomy::Edits).then(|| {
            format!(
                "{} has no setting for allowed commands",
                self.display_name()
            )
        })
    }

    /// Does this CLI report what a step cost in US dollars? Only then can
    /// `--max-cost` count its steps (tokens alone have no price here).
    fn reports_cost(&self) -> bool {
        false
    }

    /// Can this CLI stop itself at a cost (`AgentRequest::max_budget_usd`),
    /// so a cap holds inside a step and not only between steps?
    fn caps_cost_in_step(&self) -> bool {
        false
    }

    /// Does `AgentRequest::autonomy` reach the CLI as a permission setting?
    fn honors_autonomy(&self) -> bool {
        true
    }

    fn is_custom(&self) -> bool {
        false
    }

    /// Did the CLI refuse to start in this folder for a reason of its own
    /// setup (not the task), so trying again can't help? Then what to do
    /// about it, in a sentence. Read from its output after a failed run.
    fn refused_to_start(&self, _stdout: &str, _stderr: &str) -> Option<String> {
        None
    }

    /// Warnings about the CLI's own settings in the work folder that change
    /// what auto's permission flags mean (shown before a run and in
    /// `--dry-run`).
    fn workdir_warnings(&self, _workdir: &std::path::Path) -> Vec<String> {
        Vec::new()
    }

    /// Why `req` can't be started at all on this system (a command line
    /// too long for the operating system), or `None`. Checked before a run.
    fn argv_problem(&self, _req: &AgentRequest) -> Option<String> {
        None
    }
    /// Whether `AgentRequest::structured` switches the CLI to JSON output.
    fn supports_structured(&self) -> bool {
        false
    }
    /// Extract the final message and token/cost usage from captured output.
    /// CLIs without a JSON mode print plain text, which is kept verbatim —
    /// even when that text happens to be JSON (e.g. a drafted proposal).
    fn parse_output(&self, stdout: &str) -> Parsed {
        if self.supports_structured() {
            usage::parse(stdout)
        } else {
            Parsed {
                text: stdout.to_string(),
                usage: usage::Usage::default(),
                ..Default::default()
            }
        }
    }
    /// Where this CLI keeps its own commands and skills, for `auto export`
    /// and `auto teach`. `None` when it has no native format.
    fn native_layout(&self) -> Option<NativeLayout> {
        None
    }
    /// Render a flow as one of this CLI's own commands.
    fn render_command(&self, _cmd: &CommandDoc) -> Option<NativeFile> {
        None
    }

    /// Full invocation using the configured binary override, if any.
    fn invocation(&self, req: &AgentRequest, settings: &BrandSettings) -> Invocation {
        let spec = self.build(req);
        Invocation {
            program: binary_for(self, settings),
            args: spec.args,
            stdin: spec.stdin,
            env: spec.env,
        }
    }
}

/// Configured binary override, or the brand's default.
pub fn binary_for<B: Brand + ?Sized>(brand: &B, settings: &BrandSettings) -> String {
    settings
        .binary
        .as_deref()
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .unwrap_or(brand.default_binary())
        .to_string()
}

/// All brands known to this configuration: built-ins first, then custom ones.
pub fn registry(config: &Config) -> Vec<Box<dyn Brand>> {
    let mut out: Vec<Box<dyn Brand>> = vec![
        Box::new(claude::Claude),
        Box::new(copilot::Copilot),
        Box::new(gemini::Gemini),
        Box::new(codex::Codex),
    ];
    for custom in &config.custom_brands {
        // A custom brand with a built-in id replaces the built-in (ids are
        // matched ignoring case, as `--brand` is: `Claude` replaces it too).
        out.retain(|b| !b.id().eq_ignore_ascii_case(&custom.id));
        out.push(Box::new(custom::CustomAdapter::new(custom.clone())));
    }
    out
}

/// Find a brand by id (case-insensitive).
pub fn find(config: &Config, id: &str) -> Option<Box<dyn Brand>> {
    registry(config)
        .into_iter()
        .find(|b| b.id().eq_ignore_ascii_case(id))
}

/// Ids of every known brand, for menus and error hints.
pub fn ids(config: &Config) -> Vec<String> {
    registry(config)
        .iter()
        .map(|b| b.id().to_string())
        .collect()
}

/// Read-only folders the agent still has to be given to read them: those
/// not already inside one of its other folders.
pub(crate) fn readable_only(req: &AgentRequest) -> impl Iterator<Item = &PathBuf> {
    req.read_only_dirs
        .iter()
        .filter(|d| !req.add_dirs.iter().any(|a| d.starts_with(a)))
}

/// Push `flag value` when `value` is set and non-empty.
pub(crate) fn push_opt(args: &mut Vec<String>, flag: &str, value: Option<&str>) {
    if let Some(v) = value.filter(|v| !v.trim().is_empty()) {
        args.push(flag.to_string());
        args.push(v.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_s_program_comes_after_its_environment_settings() {
        let head = |p| command_words(p).next();
        assert_eq!(head("python3 -I *x.py *"), Some("python3"));
        assert_eq!(head("GAME_SMOKE=1 godot *"), Some("godot"));
        assert_eq!(head("A=1 B_2=* cargo test*"), Some("cargo"));
        assert_eq!(head("--flag=x run"), Some("--flag=x"));
        assert!(only_any(&[]) && only_any(&["*"]) && !only_any(&["log", "*"]));
    }

    #[test]
    fn full_prompt_merges_system() {
        let req = AgentRequest {
            system: Some("SYS".into()),
            prompt: "TASK".into(),
            ..Default::default()
        };
        assert!(req.full_prompt().starts_with("SYS"));
        assert!(req.full_prompt().ends_with("TASK"));
    }

    #[test]
    fn display_quotes_and_elides() {
        let inv = Invocation {
            program: "claude".into(),
            args: vec!["-p".into(), "a b".into()],
            stdin: None,
            env: vec![],
        };
        assert_eq!(inv.display(80), "claude -p 'a b'");
        let with_env = Invocation {
            env: vec![("CLAUDE_CODE_PROMPT_CACHE_TTL".into(), "5m".into())],
            ..inv.clone()
        };
        assert_eq!(
            with_env.display(80),
            "CLAUDE_CODE_PROMPT_CACHE_TTL=5m claude -p 'a b'"
        );
        assert!(inv.display(1).contains("[3 chars]"));
    }

    #[test]
    fn a_custom_brand_replaces_a_builtin_whatever_its_case() {
        let mut config = Config::default();
        config.custom_brands.push(crate::config::CustomBrand {
            id: "Claude".into(),
            binary: "my-claude".into(),
            args: vec!["run".into()],
            version_args: vec!["--version".into()],
        });
        let found = find(&config, "claude").expect("found");
        assert!(found.is_custom(), "the custom brand wins");
        assert_eq!(found.default_binary(), "my-claude");
        assert_eq!(
            ids(&config)
                .iter()
                .filter(|i| i.eq_ignore_ascii_case("claude"))
                .count(),
            1
        );
    }

    #[test]
    fn registry_contains_builtins() {
        let ids = ids(&Config::default());
        for id in ["claude", "copilot", "gemini", "codex"] {
            assert!(ids.contains(&id.to_string()));
        }
    }
}
