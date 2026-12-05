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

#[cfg(test)]
mod tests {
    use super::*;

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
