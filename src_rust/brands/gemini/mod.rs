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

    fn native_layout(&self) -> Option<NativeLayout> {
        Some(export::LAYOUT)
    }

    fn render_command(&self, cmd: &CommandDoc) -> Option<NativeFile> {
        Some(export::render(cmd))
    }

    fn build(&self, req: &AgentRequest) -> Spec {
        let mut args = vec!["-p".to_string(), NUDGE.to_string()];
        push_opt(&mut args, "--model", req.model.as_deref());
        if req.structured {
            args.extend(["--output-format".into(), "json".into()]);
        }
        args.push("--approval-mode".into());
        args.push(approval_mode(req.autonomy).into());
        if !req.add_dirs.is_empty() {
            let dirs: Vec<String> = req
                .add_dirs
                .iter()
                .map(|d| d.display().to_string())
                .collect();
            args.push(format!("--include-directories={}", dirs.join(",")));
        }
        args.extend(req.extra_args.iter().cloned());
        Spec {
            args,
            stdin: Some(req.full_prompt()),
        }
    }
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
