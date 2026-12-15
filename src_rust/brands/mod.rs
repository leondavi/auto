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
    /// How hard the model thinks (chain link → flow); `None`: the CLI's
    /// default. Only brands that [`Brand::supports_effort`] honour it.
    pub effort: Option<crate::catalog::Effort>,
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
    /// A file in the attempt's scratch folder where the CLI may write its
    /// final usage (Copilot `--usage-output-file`), read back with
    /// [`Brand::usage_from_file`]. Set by the runner; others ignore it.
    pub usage_file: Option<PathBuf>,
}

/// The program a command pattern starts with (`python3 *x.py *` →
/// `python3`), after any leading `NAME=value` environment settings
/// (`GAME_SMOKE=1 godot *` → `godot`).
pub(crate) fn command_head(pattern: &str) -> &str {
    command_words(pattern).next().unwrap_or(pattern)
}

/// A command pattern's words from its program on (leading `NAME=value`
/// environment settings skipped).
pub(crate) fn command_words(pattern: &str) -> impl Iterator<Item = &str> {
    pattern.split_whitespace().skip_while(|w| is_assignment(w))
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
}

/// A ready-to-spawn command.
#[derive(Debug, Clone, PartialEq)]
pub struct Invocation {
    pub program: String,
    pub args: Vec<String>,
    pub stdin: Option<String>,
}

impl Invocation {
    /// Shell-like rendering for `--dry-run`, eliding long arguments.
    pub fn display(&self, max_arg: usize) -> String {
        let mut out = match &self.stdin {
            Some(text) => format!("<prompt on stdin: {} chars> | ", text.chars().count()),
            None => String::new(),
        };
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

    /// What the flow's `tools` can't take away on this CLI even though it
    /// narrows tools, in a few words for a warning (`None`: nothing).
    fn tools_gap(&self, _tools: &[crate::catalog::Tool]) -> Option<String> {
        None
    }

    /// Does this CLI take a flow's `effort`? Brands without such a setting
    /// run at their default, and auto warns.
    fn supports_effort(&self) -> bool {
        false
    }

    /// Usage the CLI wrote to [`AgentRequest::usage_file`], when it reports
    /// usage that way (`None`: it doesn't, or `text` holds none).
    fn usage_from_file(&self, _text: &str) -> Option<usage::Usage> {
        None
    }

    fn is_custom(&self) -> bool {
        false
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
        // A custom brand with a built-in id replaces the built-in.
        out.retain(|b| b.id() != custom.id);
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

/// Does `args` already set `flag` (`--flag value` or `--flag=value`)? So a
/// setting auto adds never duplicates one the user passes in `extra_args`.
pub(crate) fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| {
        a == flag
            || a.strip_prefix(flag)
                .is_some_and(|rest| rest.starts_with('='))
    })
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
        assert_eq!(command_head("python3 -I *x.py *"), "python3");
        assert_eq!(command_head("GAME_SMOKE=1 godot *"), "godot");
        assert_eq!(command_head("A=1 B_2=* cargo test*"), "cargo");
        assert_eq!(command_head("--flag=x run"), "--flag=x");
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
        };
        assert_eq!(inv.display(80), "claude -p 'a b'");
        assert!(inv.display(1).contains("[3 chars]"));
    }

    #[test]
    fn a_flag_counts_in_both_spellings() {
        let args: Vec<String> = vec!["--effort=high".into(), "-x".into()];
        assert!(has_flag(&args, "--effort"));
        assert!(has_flag(&["--effort".into(), "low".into()], "--effort"));
        assert!(!has_flag(&args, "--eff"));
        assert!(!has_flag(&["--efforts".into()], "--effort"));
    }

    #[test]
    fn effort_is_honoured_only_where_the_cli_has_it() {
        let ids: Vec<String> = registry(&Config::default())
            .iter()
            .filter(|b| b.supports_effort())
            .map(|b| b.id().to_string())
            .collect();
        assert_eq!(ids, ["claude", "copilot", "codex"]);
    }

    #[test]
    fn registry_contains_builtins() {
        let ids = ids(&Config::default());
        for id in ["claude", "copilot", "gemini", "codex"] {
            assert!(ids.contains(&id.to_string()));
        }
    }
}
