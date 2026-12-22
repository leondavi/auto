//! Anthropic Claude Code (`claude`).
//!
//! The prompt goes in on stdin (`claude -p` reads it from there). Skills are
//! appended to Claude's own system prompt with `--append-system-prompt-file`,
//! so they sit beside its built-in instructions instead of inside the user
//! message. Skill folders are made readable with `--add-dir`. A read-only
//! folder is added the same way, with an `Edit(//<folder>/**)` deny rule:
//! Claude Code refuses every file-editing tool there (and shell output
//! redirected into it) in every permission mode, `bypassPermissions` too.

mod export;

use super::{push_opt, AgentRequest, Brand, Spec};
use crate::catalog::Tool;
use crate::config::Autonomy;
use crate::export::{CommandDoc, NativeFile, NativeLayout};

pub struct Claude;

impl Brand for Claude {
    fn id(&self) -> &str {
        "claude"
    }

    fn display_name(&self) -> &str {
        "Claude Code"
    }

    fn default_binary(&self) -> &str {
        "claude"
    }

    fn supports_structured(&self) -> bool {
        true
    }

    fn native_layout(&self) -> Option<NativeLayout> {
        Some(export::LAYOUT)
    }

    fn render_command(&self, cmd: &CommandDoc) -> Option<NativeFile> {
        Some(export::render(cmd))
    }

    /// File edits are refused in every mode; with full autonomy its shell
    /// commands aren't checked, so a command could still write there. A
    /// folder whose name a rule would read as a pattern can't be named in
    /// one at all.
    fn read_only_gap(
        &self,
        dir: &std::path::Path,
        req: &AgentRequest,
        _workdir: &std::path::Path,
    ) -> Option<String> {
        if !nameable(dir) {
            return Some(
                "Claude Code can't name it in a permission rule (its name has *, ?, [, ] or !)"
                    .into(),
            );
        }
        (req.autonomy == Autonomy::Full).then(|| {
            "with full autonomy Claude Code refuses only file edits there, not shell commands that write"
                .to_string()
        })
    }

    fn narrows_tools(&self) -> bool {
        true
    }

    fn reads_allow_commands(&self) -> bool {
        true
    }

    /// `Bash(<pattern>)` uses the same glob style as `allow_commands`.
    fn command_rule_gap(&self, _pattern: &str, _autonomy: Autonomy) -> Option<String> {
        None
    }

    fn reports_cost(&self) -> bool {
        true
    }

    /// `--max-budget-usd`.
    fn caps_cost_in_step(&self) -> bool {
        true
    }

    fn build(&self, req: &AgentRequest) -> Spec {
        let mut args = vec!["-p".to_string()];
        let mut stdin = req.prompt.clone();
        match &req.system_file {
            Some(file) => {
                args.push("--append-system-prompt-file".into());
                args.push(file.display().to_string());
            }
            // No file (e.g. a dry run): keep the skills with the prompt.
            None => stdin = req.full_prompt(),
        }
        push_opt(&mut args, "--model", req.model.as_deref());
        if req.structured {
            args.extend(["--output-format".into(), "json".into()]);
        }
        args.push("--permission-mode".into());
        args.push(permission_mode(req.autonomy).into());
        for dir in req.add_dirs.iter().chain(super::readable_only(req)) {
            args.push("--add-dir".into());
            args.push(dir.display().to_string());
        }
        // A folder a rule can't name gets none: as a pattern it could match
        // other folders instead (`data[1]` matches `data1`), not itself.
        for dir in req.read_only_dirs.iter().filter(|d| nameable(d)) {
            args.push("--disallowedTools".into());
            args.push(format!("Edit({}/**)", rule_path(dir)));
        }
        // Claude's patterns use the same glob style: Bash(python3 *check.py *).
        for pattern in &req.allow_commands {
            args.push("--allowedTools".into());
            args.push(format!("Bash({pattern})"));
        }
        // Only the flow's tools: `--tools` limits the built-in ones, and
        // without "mcp" / "skills" its MCP servers and its own skills stay
        // unloaded too (`--mcp-config` in extra_args still adds a server).
        if let Some(own) = &req.tools {
            // In a chain, the chain's tools, so each link's context starts
            // the same (cached once); edit tools this link may not use are
            // kept but every edit is refused.
            let tools = req.shared_tools.as_ref().unwrap_or(own);
            args.push("--tools".into());
            args.push(tool_names(tools));
            if tools.contains(&Tool::Edit) && !own.contains(&Tool::Edit) {
                args.push("--disallowedTools".into());
                args.push("Edit(//**)".into());
            }
            if !tools.contains(&Tool::Mcp) {
                args.push("--strict-mcp-config".into());
            }
            if !tools.contains(&Tool::Skills) {
                args.push("--disable-slash-commands".into());
            }
        }
        // The rest of the run's cost cap: Claude Code stops there by itself
        // (a step stopped this way can be continued in its conversation).
        if let Some(usd) = req.max_budget_usd {
            args.push("--max-budget-usd".into());
            // Rounded up, so the agent never stops short of what is left.
            args.push(format!(
                "{:.4}",
                (usd * 10_000.0).ceil().max(1.0) / 10_000.0
            ));
        }
        super::session::apply("claude", req, &mut args);
        args.extend(req.extra_args.iter().cloned());
        Spec {
            args,
            stdin: Some(stdin),
            env: cache_ttl(ttl_chosen()),
        }
    }
}

/// Claude Code's prompt-cache lifetime setting ("5m" or "1h").
pub const CACHE_TTL: &str = "CLAUDE_CODE_PROMPT_CACHE_TTL";

/// Whether the person already chose Claude Code's prompt-cache lifetime:
/// the environment variable where auto runs, or `promptCacheTtl` (or that
/// variable under `env`) in Claude Code's user settings or this folder's
/// project settings. auto's own choice would override theirs.
pub(crate) fn ttl_chosen() -> bool {
    if std::env::var_os(CACHE_TTL).is_some() {
        return true;
    }
    let user = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| crate::config::user_dir().map(|h| h.join(".claude")));
    let project = std::path::Path::new(".claude");
    user.iter()
        .map(|d| d.join("settings.json"))
        .chain([
            project.join("settings.json"),
            project.join("settings.local.json"),
        ])
        .any(|f| sets_ttl(&std::fs::read_to_string(f).unwrap_or_default()))
}

/// A Claude Code settings file that sets the prompt-cache lifetime.
fn sets_ttl(text: &str) -> bool {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    v.get("promptCacheTtl").is_some() || v.pointer(&format!("/env/{CACHE_TTL}")).is_some()
}

/// The prompt cache auto asks for: 5 minutes. Without it, a Claude
/// subscription caches for an hour, and an hour's cache writes cost 1.6
/// times as much, while the calls of one step come seconds apart (the
/// next step, or a retry, follows within minutes too). Left alone when
/// the setting is already in auto's environment, so `1h` can be chosen.
fn cache_ttl(already_set: bool) -> Vec<(String, String)> {
    if already_set {
        vec![]
    } else {
        vec![(CACHE_TTL.to_string(), "5m".to_string())]
    }
}

/// An absolute folder as a Claude Code permission rule path: `//` marks it
/// absolute (a single `/` is relative to the project), and Windows paths
/// are written POSIX-style (`C:\x` → `//c/x`).
fn rule_path(dir: &std::path::Path) -> String {
    let text = dir.display().to_string().replace('\\', "/");
    let text = text.trim_end_matches('/');
    match text.split_once(':') {
        Some((drive, rest))
            if drive.len() == 1 && drive.chars().all(|c| c.is_ascii_alphabetic()) =>
        {
            format!("//{}{rest}", drive.to_ascii_lowercase())
        }
        _ => format!("/{text}"),
    }
}

/// Can a permission rule name `dir`? Rules are gitignore-style patterns, so
/// a folder named `data[1]` or `a*b` would be read as a pattern, not as
/// itself. Escaping isn't relied on: such a folder is reported unenforced.
fn nameable(dir: &std::path::Path) -> bool {
    !dir.to_string_lossy().contains(['*', '?', '[', ']', '!'])
}

/// Claude Code's names for a flow's tools, comma-separated ("" for none).
/// Names it doesn't have are ignored (`PowerShell` outside Windows).
fn tool_names(tools: &[Tool]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for tool in Tool::ALL.into_iter().filter(|t| tools.contains(t)) {
        names.extend_from_slice(match tool {
            Tool::Read => &["Read", "Glob", "Grep"],
            Tool::Edit => &["Edit", "Write", "NotebookEdit"],
            Tool::Shell => &["Bash", "PowerShell"],
            Tool::Web => &["WebFetch", "WebSearch"],
            Tool::Agents => &["Agent"],
            Tool::Skills => &["Skill"],
            // MCP servers' tools aren't built-in ones: kept by leaving out
            // `--strict-mcp-config`.
            Tool::Mcp => &[],
        });
    }
    names.join(",")
}

/// Map auto's autonomy levels to Claude Code permission modes.
fn permission_mode(autonomy: Autonomy) -> &'static str {
    match autonomy {
        Autonomy::Plan => "plan",
        Autonomy::Edits => "acceptEdits",
        Autonomy::Full => "bypassPermissions",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn asks_for_the_five_minute_cache_unless_the_user_chose() {
        assert_eq!(
            cache_ttl(false),
            [(CACHE_TTL.to_string(), "5m".to_string())]
        );
        assert!(cache_ttl(true).is_empty());
    }

    #[test]
    fn prompt_on_stdin_skills_from_file() {
        let req = AgentRequest {
            system: Some("skills".into()),
            system_file: Some(PathBuf::from("/tmp/sys.md")),
            prompt: "go\nnow".into(),
            model: Some("opus".into()),
            ..Default::default()
        };
        let spec = Claude.build(&req);
        assert_eq!(spec.stdin.as_deref(), Some("go\nnow"));
        assert!(spec
            .args
            .windows(2)
            .any(|w| w == ["--append-system-prompt-file", "/tmp/sys.md"]));
        assert!(spec.args.windows(2).any(|w| w == ["--model", "opus"]));
        assert!(spec
            .args
            .windows(2)
            .any(|w| w == ["--permission-mode", "acceptEdits"]));
        assert!(spec.args.iter().all(|a| !a.contains('\n')));
    }

    #[test]
    fn read_only_folders_are_readable_and_edits_denied() {
        let req = AgentRequest {
            add_dirs: vec![PathBuf::from("/w/skills")],
            read_only_dirs: vec![PathBuf::from("/data/ref"), PathBuf::from("/w/skills/x")],
            ..Default::default()
        };
        let spec = Claude.build(&req);
        let pairs: Vec<[&str; 2]> = spec
            .args
            .windows(2)
            .map(|w| [w[0].as_str(), w[1].as_str()])
            .collect();
        assert!(pairs.contains(&["--add-dir", "/data/ref"]));
        // Already readable through its parent: not added twice.
        assert!(!pairs.contains(&["--add-dir", "/w/skills/x"]));
        assert!(pairs.contains(&["--disallowedTools", "Edit(//data/ref/**)"]));
        assert!(pairs.contains(&["--disallowedTools", "Edit(//w/skills/x/**)"]));
        assert_eq!(
            rule_path(std::path::Path::new("C:\\Users\\a\\logs")),
            "//c/Users/a/logs"
        );
        assert_eq!(
            Claude.read_only_gap(&PathBuf::from("/data/ref"), &req, &PathBuf::from("/w")),
            None
        );
    }

    #[test]
    fn a_folder_a_rule_would_read_as_a_pattern_is_not_enforced() {
        let odd = PathBuf::from("/data/run[1]");
        let req = AgentRequest {
            read_only_dirs: vec![odd.clone()],
            ..Default::default()
        };
        let args = Claude.build(&req).args;
        // Readable, but no rule that could match other folders instead.
        assert!(args.windows(2).any(|w| w == ["--add-dir", "/data/run[1]"]));
        assert!(!args.iter().any(|a| a.starts_with("Edit(")), "{args:?}");
        assert!(Claude
            .read_only_gap(&odd, &req, &PathBuf::from("/w"))
            .is_some_and(|w| w.contains("permission rule")));
    }

    #[test]
    fn claude_reports_and_caps_cost() {
        assert!(Claude.reports_cost() && Claude.caps_cost_in_step());
        assert!(Claude.reads_allow_commands());
        assert_eq!(
            Claude.command_rule_gap("git -C * log *", Autonomy::Edits),
            None
        );
    }

    #[test]
    fn tools_narrow_what_claude_loads() {
        let args = |tools: Option<Vec<Tool>>| {
            Claude
                .build(&AgentRequest {
                    tools,
                    ..Default::default()
                })
                .args
        };
        let all = args(None);
        assert!(!all
            .iter()
            .any(|a| a == "--tools" || a == "--strict-mcp-config"));
        let narrow = args(Some(vec![Tool::Edit, Tool::Read]));
        assert!(narrow
            .windows(2)
            .any(|w| w == ["--tools", "Read,Glob,Grep,Edit,Write,NotebookEdit"]));
        assert!(narrow.iter().any(|a| a == "--strict-mcp-config"));
        assert!(narrow.iter().any(|a| a == "--disable-slash-commands"));
        let open = args(Some(vec![Tool::Shell, Tool::Mcp, Tool::Skills]));
        assert!(open
            .windows(2)
            .any(|w| w == ["--tools", "Bash,PowerShell,Skill"]));
        assert!(!open
            .iter()
            .any(|a| a == "--strict-mcp-config" || a == "--disable-slash-commands"));
        // An empty list loads no tools at all.
        assert!(args(Some(vec![])).windows(2).any(|w| w == ["--tools", ""]));
    }

    #[test]
    fn allow_commands_become_allowed_tools() {
        let req = AgentRequest {
            allow_commands: vec!["python3 *check.py *".into()],
            ..Default::default()
        };
        let spec = Claude.build(&req);
        assert!(spec
            .args
            .windows(2)
            .any(|w| w == ["--allowedTools", "Bash(python3 *check.py *)"]));
    }
}
