//! Anthropic Claude Code (`claude`).
//!
//! The prompt goes in on stdin (`claude -p` reads it from there). Skills are
//! appended to Claude's own system prompt with `--append-system-prompt-file`,
//! so they sit beside its built-in instructions instead of inside the user
//! message. Skill folders are made readable with `--add-dir`.

use super::{push_opt, AgentRequest, Brand, Spec};
use crate::config::Autonomy;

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
        args.push("--permission-mode".into());
        args.push(permission_mode(req.autonomy).into());
        for dir in &req.add_dirs {
            args.push("--add-dir".into());
            args.push(dir.display().to_string());
        }
        args.extend(req.extra_args.iter().cloned());
        Spec {
            args,
            stdin: Some(stdin),
        }
    }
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
}
