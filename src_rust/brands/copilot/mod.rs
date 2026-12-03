//! GitHub Copilot CLI (`copilot`).
//!
//! Copilot runs non-interactively when its prompt is piped in, so the
//! prompt (with skills prepended — there is no system-prompt flag) goes on
//! stdin. `edits` allows the file-writing tool; `full` allows every tool,
//! path and URL.

mod export;

use super::{push_opt, AgentRequest, Brand, Spec};
use crate::config::Autonomy;
use crate::export::{CommandDoc, NativeFile, NativeLayout};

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
        // Copilot allows shell commands by program: shell(python3).
        for pattern in &req.allow_commands {
            args.push("--allow-tool".into());
            args.push(format!("shell({})", super::command_head(pattern)));
        }
        super::session::apply("copilot", req, &mut args);
        args.extend(req.extra_args.iter().cloned());
        Spec {
            args,
            stdin: Some(req.full_prompt()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
