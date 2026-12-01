//! OpenAI Codex CLI (`codex exec`).
//!
//! Runs non-interactively via `exec`; the trailing `-` makes it read the
//! prompt (skills prepended) from stdin. `--skip-git-repo-check` lets flows
//! target files outside a git repository (docs, slides, …).

mod export;

use super::{push_opt, AgentRequest, Brand, Spec};
use crate::config::Autonomy;
use crate::export::{CommandDoc, NativeFile, NativeLayout};

pub struct Codex;

impl Brand for Codex {
    fn id(&self) -> &str {
        "codex"
    }

    fn display_name(&self) -> &str {
        "OpenAI Codex CLI"
    }

    fn default_binary(&self) -> &str {
        "codex"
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
        // `exec`'s options come first; resuming is its subcommand:
        // `codex exec <options> resume <id|--last> -`.
        let mut args = vec!["exec".to_string()];
        args.push("--skip-git-repo-check".to_string());
        push_opt(&mut args, "--model", req.model.as_deref());
        args.push("--sandbox".into());
        args.push(sandbox(req.autonomy).into());
        for dir in &req.add_dirs {
            args.push("--add-dir".into());
            args.push(dir.display().to_string());
        }
        if req.structured {
            args.push("--json".into()); // JSON-lines events incl. token usage
        }
        args.extend(req.extra_args.iter().cloned());
        match &req.session {
            super::session::Session::Resume { id, .. } => {
                args.extend(["resume".into(), id.clone()])
            }
            super::session::Session::Last { .. } => args.extend(["resume".into(), "--last".into()]),
            _ => {}
        }
        // `-` = read the prompt from stdin; it must come last.
        args.push("-".into());
        Spec {
            args,
            stdin: Some(req.full_prompt()),
        }
    }
}

fn sandbox(autonomy: Autonomy) -> &'static str {
    match autonomy {
        Autonomy::Plan => "read-only",
        Autonomy::Edits => "workspace-write",
        Autonomy::Full => "danger-full-access",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_prompt_from_stdin() {
        let req = AgentRequest {
            prompt: "go".into(),
            ..Default::default()
        };
        let spec = Codex.build(&req);
        assert_eq!(spec.args.first().map(String::as_str), Some("exec"));
        assert_eq!(spec.args.last().map(String::as_str), Some("-"));
        assert_eq!(spec.stdin.as_deref(), Some("go"));
    }
}
