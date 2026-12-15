//! GitHub Copilot CLI (`copilot`).
//!
//! Copilot runs non-interactively when its prompt is piped in, so the
//! prompt (with skills prepended — there is no system-prompt flag) goes on
//! stdin. `edits` allows the file-writing tool; `full` allows every tool,
//! path and URL.
//!
//! For token and cost reports it prints JSON lines (`--output-format json`:
//! its session events, then a `result` record with the session id) and
//! writes its final usage to `--usage-output-file` (tokens per model, and
//! AI credits as `totalNanoAiu`: 10^9 nano AIU = 1 AI credit = US$0.01).
//!
//! A flow's `tools` are narrowed by leaving out, with `--excluded-tools`,
//! the built-in tools of each kind the flow doesn't list (names from
//! `copilot help permissions`, GitHub's docs and the CLI's own tool table),
//! and its built-in MCP servers with `--disable-builtin-mcps`. Leaving out
//! never breaks a flow the way an allow-list missing one of a model's own
//! edit tools (`apply_patch`, `str_replace_editor`) would.

mod export;

use serde_json::Value;

use super::{push_opt, AgentRequest, Brand, Spec};
use crate::catalog::Tool;
use crate::config::Autonomy;
use crate::export::{CommandDoc, NativeFile, NativeLayout};
use crate::usage::{Parsed, Usage};

/// Nano AI units per US dollar: 10^9 per AI credit, 100 credits per dollar.
const NANO_AIU_PER_USD: f64 = 1e11;

pub struct Copilot;

impl Brand for Copilot {
    fn id(&self) -> &str {
        "copilot"
    }

    fn display_name(&self) -> &str {
        "GitHub Copilot CLI"
    }

    fn default_binary(&self) -> &str {
        "copilot"
    }

    fn native_layout(&self) -> Option<NativeLayout> {
        Some(export::LAYOUT)
    }

    fn render_command(&self, cmd: &CommandDoc) -> Option<NativeFile> {
        Some(export::render(cmd))
    }

    fn supports_structured(&self) -> bool {
        true
    }

    /// The final message and session id from its JSON lines; plain text
    /// (no JSON mode) is kept verbatim. Tokens and cost come from the
    /// usage file ([`Copilot::usage_from_file`]): the JSON lines have none.
    fn parse_output(&self, stdout: &str) -> Parsed {
        parse_events(stdout).unwrap_or_else(|| Parsed {
            text: stdout.to_string(),
            ..Parsed::default()
        })
    }

    /// `--usage-output-file`: tokens summed over every model (main agent
    /// and subagents), and the AI credits as dollars.
    fn usage_from_file(&self, text: &str) -> Option<Usage> {
        usage_from_metrics(&serde_json::from_str(text).ok()?)
    }

    /// `--reasoning-effort <level>` (none, minimal, low, medium, high,
    /// xhigh, max; which ones depends on the model).
    fn supports_effort(&self) -> bool {
        true
    }

    fn narrows_tools(&self) -> bool {
        true
    }

    /// `--disable-builtin-mcps` turns off only Copilot's own MCP servers.
    fn tools_gap(&self, tools: &[Tool]) -> Option<String> {
        (!tools.contains(&Tool::Mcp)).then(|| {
            "GitHub Copilot CLI turns off only its built-in MCP servers: servers you added yourself \
             (~/.copilot/mcp-config.json) stay loaded although the flow's \"tools\" leave out \"mcp\""
                .to_string()
        })
    }

    /// Plan autonomy allows no writes; otherwise a folder it may read, it
    /// may write (its only per-folder protection is an opt-in sandbox set
    /// up in the user's own settings).
    fn read_only_gap(
        &self,
        _dir: &std::path::Path,
        req: &AgentRequest,
        _workdir: &std::path::Path,
    ) -> Option<String> {
        (req.autonomy != Autonomy::Plan)
            .then(|| "GitHub Copilot CLI can't keep one folder read-only".to_string())
    }

    fn build(&self, req: &AgentRequest) -> Spec {
        let mut args = Vec::new();
        push_opt(&mut args, "--model", req.model.as_deref());
        if let Some(effort) = req.effort {
            if !super::has_flag(&req.extra_args, "--reasoning-effort") {
                args.extend(["--reasoning-effort".into(), effort.label().into()]);
            }
        }
        if req.structured {
            args.extend(["--output-format".into(), "json".into()]);
        }
        // Written when the session ends, in every output mode.
        if let Some(file) = &req.usage_file {
            args.push("--usage-output-file".into());
            args.push(file.display().to_string());
        }
        if let Some(tools) = &req.tools {
            let left_out = excluded_tools(tools);
            // `=` and commas: the flag takes several values and would
            // otherwise swallow the arguments after it.
            if !left_out.is_empty() {
                args.push(format!("--excluded-tools={}", left_out.join(",")));
            }
            if !tools.contains(&Tool::Mcp) {
                args.push("--disable-builtin-mcps".into());
            }
        }
        match req.autonomy {
            Autonomy::Plan => {}
            Autonomy::Edits => {
                args.push("--allow-tool".into());
                args.push("write".into());
            }
            Autonomy::Full => args.push("--allow-all".into()),
        }
        // Read-only folders too: Copilot reads only folders it was given,
        // and a given folder is writable.
        for dir in req.add_dirs.iter().chain(super::readable_only(req)) {
            args.push("--add-dir".into());
            args.push(dir.display().to_string());
        }
        for pattern in &req.allow_commands {
            args.push("--allow-tool".into());
            args.push(shell_rule(pattern));
        }
        super::session::apply("copilot", req, &mut args);
        args.extend(req.extra_args.iter().cloned());
        Spec {
            args,
            stdin: Some(req.full_prompt()),
        }
    }
}

/// Tools Copilot matches together with their first subcommand
/// (`shell(git status)`), per `copilot help permissions`.
const SUBCOMMAND_TOOLS: &[&str] = &[
    "git", "gh", "npm", "pnpm", "yarn", "cargo", "go", "pip", "mvn", "gradle", "dotnet",
];

/// The Copilot rule for an `allow_commands` pattern. Copilot matches most
/// commands by program only (`python3 -I *` → `shell(python3)`). For tools
/// it matches with their subcommand, a fixed subcommand is kept, so
/// `git status*` allows `git status` and not `git push`. A pattern with no
/// fixed subcommand (`git *`) still allows the whole tool. A pair Copilot
/// doesn't recognise is refused, never widened.
fn shell_rule(pattern: &str) -> String {
    // Leading `NAME=value` words set the environment; the program comes
    // after them (`GAME_SMOKE=1 godot *` → `shell(godot)`).
    let mut words = super::command_words(pattern);
    let head = words.next().unwrap_or(pattern);
    let sub = words
        .next()
        .map(|w| w.trim_end_matches('*'))
        .filter(|w| !w.is_empty() && !w.starts_with('-'))
        .filter(|w| {
            w.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        });
    match sub {
        Some(sub) if SUBCOMMAND_TOOLS.contains(&head) => format!("shell({head} {sub})"),
        _ => format!("shell({head})"),
    }
}

/// Copilot's built-in tools of one of auto's kinds. Sources: GitHub's
/// "Allowing tools" page (`bash`, `edit`, `view`, `grep`, `glob`,
/// `web_fetch`, `web_search`), the CLI's own file-tool table (`view`,
/// `glob`, `grep`, `rg`, `edit`, `create`, `str_replace_editor`,
/// `apply_patch`), its bundled agent definitions and changelog (the
/// `*_bash` / `*_powershell` companions, `task` and `*_agent(s)`), and
/// `skill`. MCP servers' tools aren't built in: see `--disable-builtin-mcps`.
fn tool_names(tool: Tool) -> &'static [&'static str] {
    match tool {
        Tool::Read => &["view", "grep", "glob", "rg"],
        // `str_replace_editor` reads too; it goes only with "edit", so a
        // flow that may edit keeps every edit tool its model may use.
        Tool::Edit => &["edit", "create", "apply_patch", "str_replace_editor"],
        Tool::Shell => &[
            "bash",
            "read_bash",
            "write_bash",
            "stop_bash",
            "list_bash",
            "powershell",
            "read_powershell",
            "write_powershell",
            "stop_powershell",
            "list_powershell",
        ],
        Tool::Web => &["web_fetch", "web_search"],
        Tool::Agents => &[
            "task",
            "read_agent",
            "list_agents",
            "write_agent",
            "stop_agent",
        ],
        Tool::Skills => &["skill"],
        Tool::Mcp => &[],
    }
}

/// The built-in tools of every kind the flow's `tools` leave out.
fn excluded_tools(tools: &[Tool]) -> Vec<&'static str> {
    Tool::ALL
        .into_iter()
        .filter(|t| !tools.contains(t))
        .flat_map(tool_names)
        .copied()
        .collect()
}

/// `--output-format json`: one event per line (`assistant.message`, …),
/// then `{"type": "result", "sessionId": …, "exitCode": …}`. `None` when
/// the output isn't Copilot's JSON lines.
fn parse_events(stdout: &str) -> Option<Parsed> {
    let events: Vec<Value> = stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .filter(|v| v.get("type").and_then(Value::as_str).is_some())
        .collect();
    let kind = |e: &Value| e["type"].as_str().unwrap_or_default().to_string();
    let copilot = events.iter().any(|e| {
        let k = kind(e);
        k == "result" || k.starts_with("assistant.") || k.starts_with("session.")
    });
    if !copilot {
        return None;
    }
    // The main agent's replies (a subagent's carry its `agentId`).
    let replies: Vec<&Value> = events
        .iter()
        .filter(|e| kind(e) == "assistant.message" && e.get("agentId").is_none())
        .filter(|e| {
            e.pointer("/data/content")
                .and_then(Value::as_str)
                .is_some_and(|c| !c.trim().is_empty())
        })
        .collect();
    // The last reply, with the other parts of the same model call (a
    // response can be split at reasoning boundaries).
    let text = match replies.last() {
        Some(last) => {
            let call = last.pointer("/data/apiCallId").and_then(Value::as_str);
            let parts: Vec<&str> = match call {
                Some(id) => replies
                    .iter()
                    .filter(|e| e.pointer("/data/apiCallId").and_then(Value::as_str) == Some(id))
                    .filter_map(|e| e.pointer("/data/content").and_then(Value::as_str))
                    .collect(),
                None => last
                    .pointer("/data/content")
                    .and_then(Value::as_str)
                    .into_iter()
                    .collect(),
            };
            parts.join("\n\n")
        }
        None => String::new(),
    };
    let session_id = events
        .iter()
        .rev()
        .find_map(|e| match kind(e).as_str() {
            "result" => e.get("sessionId").and_then(Value::as_str),
            "session.start" => e.pointer("/data/sessionId").and_then(Value::as_str),
            _ => None,
        })
        .filter(|s| !s.is_empty())
        .map(String::from);
    Some(Parsed {
        text,
        session_id,
        ..Parsed::default()
    })
}

/// The usage file: `modelMetrics.<model>.usage` (`inputTokens` includes the
/// cache reads and writes, as auto counts them) and `totalNanoAiu`. No
/// dollar cost when Copilot says the AI-credit total is unavailable (legacy
/// premium-request billing, a provider of your own).
fn usage_from_metrics(doc: &Value) -> Option<Usage> {
    let models = doc.get("modelMetrics")?.as_object()?;
    let tokens = |key: &str| -> Option<u64> {
        let values: Vec<u64> = models
            .values()
            .filter_map(|m| m.pointer(&format!("/usage/{key}")).and_then(Value::as_u64))
            .collect();
        (!values.is_empty()).then(|| values.iter().sum())
    };
    let nano = doc.get("totalNanoAiu").and_then(Value::as_f64);
    let cost_usd = match doc.get("aiCreditsStatus").and_then(Value::as_str) {
        Some("unavailable") => None,
        Some(_) => nano,
        // Not said: a zero is no claim that it was free.
        None => nano.filter(|n| *n > 0.0),
    }
    .map(|n| n / NANO_AIU_PER_USD);
    let usage = Usage {
        input_tokens: tokens("inputTokens"),
        output_tokens: tokens("outputTokens"),
        cost_usd,
        cache_read_tokens: tokens("cacheReadTokens"),
        cache_write_tokens: tokens("cacheWriteTokens"),
    };
    (!usage.is_empty()).then_some(usage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Effort;

    #[test]
    fn effort_becomes_reasoning_effort_once() {
        let mut req = AgentRequest {
            effort: Some(Effort::Medium),
            ..Default::default()
        };
        assert!(Copilot
            .build(&req)
            .args
            .windows(2)
            .any(|w| w == ["--reasoning-effort", "medium"]));
        req.extra_args = vec!["--reasoning-effort".into(), "max".into()];
        let args = Copilot.build(&req).args;
        assert_eq!(
            args.iter().filter(|a| *a == "--reasoning-effort").count(),
            1
        );
        assert!(!args.iter().any(|a| a == "medium"));
    }

    #[test]
    fn tools_the_flow_leaves_out_are_excluded() {
        let args = |tools: Option<Vec<Tool>>| {
            Copilot
                .build(&AgentRequest {
                    tools,
                    ..Default::default()
                })
                .args
        };
        let all = args(None);
        assert!(!all
            .iter()
            .any(|a| a.starts_with("--excluded-tools") || a == "--disable-builtin-mcps"));
        let narrow = args(Some(vec![Tool::Read, Tool::Edit]));
        let excluded = narrow
            .iter()
            .find_map(|a| a.strip_prefix("--excluded-tools="))
            .expect("excluded tools");
        let names: Vec<&str> = excluded.split(',').collect();
        for kept in ["view", "grep", "edit", "create", "apply_patch"] {
            assert!(!names.contains(&kept), "{kept} kept");
        }
        for gone in [
            "bash",
            "powershell",
            "web_fetch",
            "web_search",
            "task",
            "skill",
        ] {
            assert!(names.contains(&gone), "{gone} excluded");
        }
        assert!(narrow.iter().any(|a| a == "--disable-builtin-mcps"));
        // Every kind listed: nothing left out, MCP servers kept.
        let every = args(Some(Tool::ALL.to_vec()));
        assert!(!every
            .iter()
            .any(|a| a.starts_with("--excluded-tools") || a == "--disable-builtin-mcps"));
        assert!(Copilot.tools_gap(&Tool::ALL).is_none());
        assert!(Copilot.tools_gap(&[Tool::Read]).is_some());
    }

    #[test]
    fn json_mode_and_the_usage_file_are_asked_for() {
        let req = AgentRequest {
            structured: true,
            usage_file: Some(std::path::PathBuf::from("/s/usage-1.json")),
            ..Default::default()
        };
        let args = Copilot.build(&req).args;
        assert!(args.windows(2).any(|w| w == ["--output-format", "json"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--usage-output-file", "/s/usage-1.json"]));
        let plain = Copilot.build(&AgentRequest::default()).args;
        assert!(!plain
            .iter()
            .any(|a| a == "--output-format" || a == "--usage-output-file"));
    }

    #[test]
    fn final_message_and_session_from_json_lines() {
        let out = [
            r#"{"type":"session.start","data":{"sessionId":"s-1","version":1,"producer":"copilot-agent","copilotVersion":"1.0.120","startTime":"x"}}"#,
            r#"{"type":"assistant.message","data":{"messageId":"m1","content":"Looking.","apiCallId":"c1","toolRequests":[{}]}}"#,
            r#"{"type":"assistant.message","agentId":"sub","data":{"messageId":"m2","content":"subagent text","apiCallId":"c2"}}"#,
            r#"{"type":"assistant.message","data":{"messageId":"m3","content":"Done: fixed it.","apiCallId":"c3"}}"#,
            r#"{"type":"assistant.message","data":{"messageId":"m4","content":"AUTO_FAILED: no","apiCallId":"c3","chunkIndex":1}}"#,
            r#"{"type":"result","sessionId":"s-1","exitCode":0,"usage":{"premiumRequests":1,"totalApiDurationMs":5}}"#,
        ]
        .join("\n");
        let p = Copilot.parse_output(&out);
        assert_eq!(p.text, "Done: fixed it.\n\nAUTO_FAILED: no");
        assert_eq!(p.session_id.as_deref(), Some("s-1"));
        assert!(p.usage.is_empty());
        // Plain text (no JSON mode) is kept as it is, JSON in it too.
        let plain = "Here is the plan:\n{\"type\":\"draft\"}\n";
        assert_eq!(Copilot.parse_output(plain).text, plain);
    }

    #[test]
    fn usage_file_gives_tokens_and_dollars() {
        let file = r#"{
            "aiCreditsStatus": "complete",
            "totalPremiumRequestCost": 0,
            "totalNanoAiu": 250000000000,
            "modelMetrics": {
              "claude-sonnet": {"requests": {"count": 3, "cost": 0},
                "usage": {"inputTokens": 9000, "outputTokens": 400, "cacheReadTokens": 6000, "cacheWriteTokens": 1000}},
              "gpt-mini": {"requests": {"count": 1, "cost": 0},
                "usage": {"inputTokens": 1000, "outputTokens": 100, "cacheReadTokens": 0, "cacheWriteTokens": 0}}
            }
        }"#;
        let u = Copilot.usage_from_file(file).unwrap();
        assert_eq!(u.input_tokens, Some(10_000));
        assert_eq!(u.output_tokens, Some(500));
        assert_eq!(u.cache_read_tokens, Some(6000));
        assert_eq!(u.cache_write_tokens, Some(1000));
        // 2.5e11 nano AIU = 250 AI credits = $2.50.
        assert!((u.cost_usd.unwrap() - 2.5).abs() < 1e-9);
        let legacy = file.replace("\"complete\"", "\"unavailable\"");
        assert_eq!(Copilot.usage_from_file(&legacy).unwrap().cost_usd, None);
        assert!(Copilot.usage_from_file("not json").is_none());
    }

    #[test]
    fn allowed_commands_keep_a_fixed_subcommand() {
        assert_eq!(shell_rule("git status*"), "shell(git status)");
        assert_eq!(shell_rule("git diff *"), "shell(git diff)");
        assert_eq!(shell_rule("npm test"), "shell(npm test)");
        assert_eq!(shell_rule("git *"), "shell(git)");
        assert_eq!(shell_rule("git -C *"), "shell(git)");
        assert_eq!(shell_rule("python3 -I *check.py *"), "shell(python3)");
        assert_eq!(shell_rule("auto handover *"), "shell(auto)");
        assert_eq!(shell_rule("GAME_SMOKE=1 godot *"), "shell(godot)");
        assert_eq!(shell_rule("A=1 B_2=x cargo test*"), "shell(cargo test)");
        assert_eq!(shell_rule("GAME_SHOT=* godot *"), "shell(godot)");
        let req = AgentRequest {
            allow_commands: vec!["git status*".into()],
            autonomy: Autonomy::Edits,
            ..Default::default()
        };
        let args = Copilot.build(&req).args;
        assert!(args.contains(&"shell(git status)".to_string()), "{args:?}");
        assert!(!args.contains(&"shell(git)".to_string()));
    }

    #[test]
    fn full_prompt_on_stdin() {
        let req = AgentRequest {
            system: Some("skills".into()),
            prompt: "go".into(),
            autonomy: Autonomy::Full,
            ..Default::default()
        };
        let spec = Copilot.build(&req);
        let stdin = spec.stdin.unwrap();
        assert!(stdin.starts_with("skills") && stdin.ends_with("go"));
        assert!(spec.args.contains(&"--allow-all".to_string()));
    }
}
