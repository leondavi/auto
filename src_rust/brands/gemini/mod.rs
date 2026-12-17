//! Google Gemini CLI (`gemini`).
//!
//! The prompt (skills prepended) goes on stdin; Gemini appends the `-p`
//! text to it, so `-p` carries a one-line nudge. Skill folders join the
//! workspace via `--include-directories=` (the `=` form, because the flag is
//! greedy and would swallow following arguments).

mod export;

use super::{push_opt, AgentRequest, Brand, Spec};
use crate::config::Autonomy;
use crate::export::{CommandDoc, NativeFile, NativeLayout};

pub struct Gemini;

/// Appended by Gemini after the stdin text.
const NUDGE: &str = "Carry out the instructions above.";

impl Brand for Gemini {
    fn id(&self) -> &str {
        "gemini"
    }

    fn display_name(&self) -> &str {
        "Gemini CLI"
    }

    fn default_binary(&self) -> &str {
        "gemini"
    }

    fn supports_structured(&self) -> bool {
        true
    }

    /// Gemini often routes through several models in one run (e.g. a flash
    /// router plus pro); sum every model's tokens, not just the first.
    fn parse_output(&self, stdout: &str) -> crate::usage::Parsed {
        let mut parsed = crate::usage::parse(stdout);
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(stdout.trim()) {
            if let Some(models) = v.pointer("/stats/models").and_then(|m| m.as_object()) {
                let tokens = |key: &str| -> Option<u64> {
                    let values: Vec<u64> = models
                        .values()
                        .filter_map(|m| m["tokens"][key].as_u64())
                        .collect();
                    (!values.is_empty()).then(|| values.iter().sum())
                };
                if let Some(i) = tokens("prompt") {
                    parsed.usage.input_tokens = Some(i);
                }
                if let Some(o) = tokens("candidates") {
                    parsed.usage.output_tokens = Some(o);
                }
                // Implicit context caching: part of `prompt`, billed less.
                if let Some(c) = tokens("cached") {
                    parsed.usage.cache_read_tokens = Some(c);
                }
            }
        }
        parsed
    }

    fn native_layout(&self) -> Option<NativeLayout> {
        Some(export::LAYOUT)
    }

    fn render_command(&self, cmd: &CommandDoc) -> Option<NativeFile> {
        Some(export::render(cmd))
    }

    /// `--include-directories=` is comma-separated: a comma in a folder's
    /// name would turn one folder into two different paths.
    fn can_share(&self, dir: &std::path::Path) -> bool {
        !dir.to_string_lossy().contains(',')
    }

    /// Plan mode writes nowhere; otherwise a folder it can read, it can
    /// write (its policy rules match the raw paths the model writes, which
    /// a relative path or a link gets past).
    fn read_only_gap(
        &self,
        _dir: &std::path::Path,
        req: &AgentRequest,
        _workdir: &std::path::Path,
    ) -> Option<String> {
        (req.autonomy != Autonomy::Plan)
            .then(|| "Gemini CLI can't keep one folder read-only".to_string())
    }

    fn reads_allow_commands(&self) -> bool {
        true
    }

    fn command_rule_gap(&self, pattern: &str, autonomy: Autonomy) -> Option<String> {
        (autonomy == Autonomy::Edits)
            .then(|| shell_prefix(pattern).1)
            .flatten()
    }

    fn build(&self, req: &AgentRequest) -> Spec {
        let mut args = vec!["-p".to_string(), NUDGE.to_string()];
        push_opt(&mut args, "--model", req.model.as_deref());
        if req.structured {
            args.extend(["--output-format".into(), "json".into()]);
        }
        args.push("--approval-mode".into());
        args.push(approval_mode(req.autonomy).into());
        // Read-only folders too: Gemini can't read outside its workspace,
        // and has no setting that keeps one folder read-only.
        let shared: Vec<&std::path::PathBuf> = req
            .add_dirs
            .iter()
            .chain(super::readable_only(req))
            .collect();
        if shared.iter().any(|d| self.can_share(d)) {
            let dirs: Vec<String> = shared
                .iter()
                .map(|d| d.display().to_string())
                .filter(|d| !d.contains(','))
                .collect();
            args.push(format!("--include-directories={}", dirs.join(",")));
        }
        // Gemini allows shell commands by how they start.
        for prefix in req.allow_commands.iter().filter_map(|p| shell_prefix(p).0) {
            args.push(format!("--allowed-tools=run_shell_command({prefix})"));
        }
        super::session::apply("gemini", req, &mut args);
        args.extend(req.extra_args.iter().cloned());
        Spec {
            args,
            stdin: Some(req.full_prompt()),
            env: vec![],
        }
    }
}

/// The start of a command that Gemini's `run_shell_command(<start>)` rule
/// allows for an `allow_commands` pattern: its words up to the first one
/// that is a pattern (a word like `status*` keeps `status`; an option like
/// `--file=*` keeps nothing), and how that differs from the pattern (for
/// the warning; `None` when it allows no more). `git status*` →
/// `git status`; `git -C * log *` → `git -C`, which allows every `git -C`
/// command. A pattern that starts with a pattern gets no rule: refused,
/// never widened.
fn shell_prefix(pattern: &str) -> (Option<String>, Option<String>) {
    let words: Vec<&str> = super::command_words(pattern).collect();
    let mut prefix: Vec<&str> = Vec::new();
    let mut rest: &[&str] = &[];
    for (i, word) in words.iter().enumerate() {
        if !super::is_glob(word) {
            prefix.push(word);
            continue;
        }
        let literal = word.trim_end_matches('*');
        if !literal.is_empty() && !super::is_glob(literal) && !literal.starts_with('-') {
            prefix.push(literal);
            rest = &words[i + 1..];
        } else {
            rest = &words[i..];
        }
        break;
    }
    if prefix.is_empty() {
        let why = (!words.is_empty()).then(|| {
            "Gemini CLI matches a command by how it starts, and this one starts with a pattern — no rule given, so the command is refused".to_string()
        });
        return (None, why);
    }
    let start = prefix.join(" ");
    let gap = (!super::only_any(rest)).then(|| {
        format!("Gemini CLI matches a command by how it starts: it allows every command that starts \"{start}\"")
    });
    (Some(start), gap)
}

fn approval_mode(autonomy: Autonomy) -> &'static str {
    match autonomy {
        Autonomy::Plan => "plan",
        Autonomy::Edits => "auto_edit",
        Autonomy::Full => "yolo",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_tokens_across_models() {
        let out = r#"{"response":"ok","stats":{"models":{
            "gemini-flash":{"tokens":{"prompt":100,"candidates":5}},
            "gemini-pro":{"tokens":{"prompt":900,"candidates":40,"cached":600}}}}}"#;
        let p = Gemini.parse_output(out);
        assert_eq!(p.text, "ok");
        assert_eq!(p.usage.input_tokens, Some(1000));
        assert_eq!(p.usage.output_tokens, Some(45));
        assert_eq!(p.usage.cache_read_tokens, Some(600));
    }

    #[test]
    fn allowed_commands_match_by_how_they_start() {
        let quiet = |p: &str, want: &str| {
            assert_eq!(shell_prefix(p), (Some(want.to_string()), None), "{p}");
        };
        quiet("git status*", "git status");
        quiet("git *", "git");
        quiet("auto handover next*", "auto handover next");
        quiet("cargo test", "cargo test");
        quiet("GAME_SMOKE=1 godot *", "godot");
        let (start, gap) = shell_prefix("git -C * log *");
        assert_eq!(start.as_deref(), Some("git -C"));
        assert!(gap.is_some_and(|g| g.contains("starts \"git -C\"")));
        let (start, gap) = shell_prefix("python3 *check.py --out=* *");
        assert_eq!(start.as_deref(), Some("python3"));
        assert!(gap.is_some());
        assert_eq!(
            shell_prefix("pytest --rootdir=* *").0.as_deref(),
            Some("pytest")
        );
        let (start, gap) = shell_prefix("*check.sh *");
        assert_eq!(start, None);
        assert!(gap.is_some_and(|g| g.contains("refused")));

        let req = AgentRequest {
            allow_commands: vec!["git status*".into(), "*check.sh".into()],
            ..Default::default()
        };
        let args = Gemini.build(&req).args;
        assert!(args.contains(&"--allowed-tools=run_shell_command(git status)".to_string()));
        assert!(!args.iter().any(|a| a.contains("check")), "{args:?}");
        assert!(Gemini
            .command_rule_gap("git -C * log *", Autonomy::Edits)
            .is_some());
        assert!(Gemini
            .command_rule_gap("git log*", Autonomy::Edits)
            .is_none());
    }

    #[test]
    fn maps_autonomy_and_uses_stdin() {
        let req = AgentRequest {
            prompt: "go".into(),
            ..Default::default()
        };
        let spec = Gemini.build(&req);
        assert!(spec
            .args
            .windows(2)
            .any(|w| w == ["--approval-mode", "auto_edit"]));
        assert_eq!(spec.stdin.as_deref(), Some("go"));
    }
}
