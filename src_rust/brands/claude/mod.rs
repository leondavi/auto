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
            for path in deny_paths(dir) {
                args.push("--disallowedTools".into());
                args.push(format!("Edit({}/**)", rule_path(&path)));
            }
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
            env: cache_ttl(ttl_chosen_in(req.workdir.as_deref())),
        }
    }

    /// Project settings in the work folder are merged with auto's flags:
    /// an allow rule there lets the agent run commands that are not in
    /// `allow_commands` (under `plan` too), and hooks there run on every
    /// tool call.
    fn workdir_warnings(&self, workdir: &std::path::Path) -> Vec<String> {
        let dir = workdir.join(".claude");
        ["settings.json", "settings.local.json"]
            .iter()
            .filter_map(|name| {
                let file = dir.join(name);
                let text = std::fs::read_to_string(&file).ok()?;
                let what = widening_settings(&text)?;
                Some(format!(
                    "{} sets {what}: Claude Code adds them to auto's permission flags, so the agent may run more than allow_commands and the autonomy level say (plan included) — review that file, or run in a folder whose settings you trust",
                    file.display()
                ))
            })
            .collect()
    }
}

/// What a Claude Code settings file sets that widens what an agent may do
/// past auto's flags: `permissions.allow` rules and `hooks`, in words.
fn widening_settings(text: &str) -> Option<String> {
    let v = serde_json::from_str::<serde_json::Value>(text).ok()?;
    let mut found = Vec::new();
    if v.pointer("/permissions/allow")
        .and_then(|a| a.as_array())
        .is_some_and(|a| !a.is_empty())
    {
        found.push("permissions.allow rules");
    }
    if v.get("hooks")
        .and_then(|h| h.as_object())
        .is_some_and(|h| !h.is_empty())
    {
        found.push("hooks");
    }
    (!found.is_empty()).then(|| found.join(" and "))
}

/// Claude Code's prompt-cache lifetime setting ("5m" or "1h").
pub const CACHE_TTL: &str = "CLAUDE_CODE_PROMPT_CACHE_TTL";

/// Other environment variables that choose the cache lifetime: forcing
/// five minutes, or asking for an hour. `CACHE_TTL` set by auto would
/// override the second (Claude Code ranks its own variable first).
const TTL_CHOICES: [&str; 3] = [
    CACHE_TTL,
    "ENABLE_PROMPT_CACHING_1H",
    "FORCE_PROMPT_CACHING_5M",
];

/// Whether the person already chose Claude Code's prompt-cache lifetime,
/// with the project settings of the folder auto runs in. See
/// [`ttl_chosen_in`].
pub(crate) fn ttl_chosen() -> bool {
    ttl_chosen_in(None)
}

/// Whether the person already chose Claude Code's prompt-cache lifetime:
/// one of [`TTL_CHOICES`] in auto's environment, or `promptCacheTtl` (or
/// one of those variables under `env`) in Claude Code's user settings or
/// the project settings of `workdir` (`None`: where auto runs), the folder
/// the agent runs in. auto's own choice would override theirs.
pub(crate) fn ttl_chosen_in(workdir: Option<&std::path::Path>) -> bool {
    if TTL_CHOICES.iter().any(|k| std::env::var_os(k).is_some()) {
        return true;
    }
    let user = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| crate::config::user_dir().map(|h| h.join(".claude")));
    let project = workdir
        .unwrap_or_else(|| std::path::Path::new("."))
        .join(".claude");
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
    v.get("promptCacheTtl").is_some()
        || TTL_CHOICES
            .iter()
            .any(|k| v.pointer(&format!("/env/{k}")).is_some())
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

/// The paths a read-only folder's deny rule names: as written and, when it
/// differs, as resolved (`/tmp/x` is `/private/tmp/x` on macOS; a symlink
/// leads elsewhere), so the rule holds whichever one Claude Code checks.
fn deny_paths(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut paths = vec![dir.to_path_buf()];
    if let Ok(real) = std::fs::canonicalize(dir) {
        // Windows resolves to `\\?\C:\x`; rules name plain `C:\x`.
        let text = real.display().to_string();
        let real = match text.strip_prefix(r"\\?\") {
            Some(rest) if !rest.starts_with("UNC") => std::path::PathBuf::from(rest),
            Some(_) => return paths,
            None => real,
        };
        if nameable(&real) && real != dir {
            paths.push(real);
        }
    }
    paths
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
    fn the_cache_choice_is_read_from_the_agent_s_folder() {
        let dir = std::env::temp_dir().join(format!("auto-ttl-{}", crate::ids::uuid_v4()));
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        assert!(!sets_ttl("{}"));
        assert!(sets_ttl(r#"{"env":{"ENABLE_PROMPT_CACHING_1H":"1"}}"#));
        assert!(sets_ttl(r#"{"promptCacheTtl":"1h"}"#));
        std::fs::write(
            dir.join(".claude/settings.local.json"),
            r#"{"promptCacheTtl":"1h"}"#,
        )
        .unwrap();
        // Unless the environment already chose, the folder's choice counts
        // (and auto then sets nothing).
        if !TTL_CHOICES.iter().any(|k| std::env::var_os(k).is_some()) {
            assert!(ttl_chosen_in(Some(&dir)));
            let spec = Claude.build(&AgentRequest {
                workdir: Some(dir.clone()),
                ..Default::default()
            });
            assert!(spec.env.is_empty(), "{:?}", spec.env);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn project_settings_that_widen_permissions_are_warned_about() {
        assert_eq!(widening_settings("{}"), None);
        assert_eq!(widening_settings(r#"{"permissions":{"allow":[]}}"#), None);
        assert_eq!(
            widening_settings(r#"{"permissions":{"allow":["Bash"]},"hooks":{"PreToolUse":[]}}"#)
                .as_deref(),
            Some("permissions.allow rules and hooks")
        );
        let dir = std::env::temp_dir().join(format!("auto-wide-{}", crate::ids::uuid_v4()));
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        assert!(Claude.workdir_warnings(&dir).is_empty());
        std::fs::write(
            dir.join(".claude/settings.json"),
            r#"{"permissions":{"allow":["Bash(npm *)"]}}"#,
        )
        .unwrap();
        let w = Claude.workdir_warnings(&dir);
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("permissions.allow rules"), "{w:?}");
        let _ = std::fs::remove_dir_all(&dir);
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

    #[cfg(unix)]
    #[test]
    fn a_read_only_folder_is_denied_by_its_written_and_its_real_path() {
        let root = std::env::temp_dir().join(format!("auto-deny-{}", std::process::id()));
        let (real, link) = (root.join("real"), root.join("link"));
        std::fs::create_dir_all(&real).unwrap();
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let req = AgentRequest {
            read_only_dirs: vec![link.clone()],
            ..Default::default()
        };
        let args = Claude.build(&req).args;
        let denied: Vec<&String> = args
            .windows(2)
            .filter(|w| w[0] == "--disallowedTools")
            .map(|w| &w[1])
            .collect();
        let rule = |p: &std::path::Path| format!("Edit({}/**)", rule_path(p));
        let resolved = std::fs::canonicalize(&link).unwrap();
        assert!(denied.contains(&&rule(&link)), "{denied:?}");
        assert!(denied.contains(&&rule(&resolved)), "{denied:?}");
        assert_eq!(denied.len(), 2, "{denied:?}");
        // A folder that is already its real path gets one rule.
        let resolved_req = AgentRequest {
            read_only_dirs: vec![resolved],
            ..Default::default()
        };
        let args = Claude.build(&resolved_req).args;
        assert_eq!(args.iter().filter(|a| a.starts_with("Edit(")).count(), 1);
        let _ = std::fs::remove_dir_all(&root);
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
