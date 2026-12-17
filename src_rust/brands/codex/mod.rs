//! OpenAI Codex CLI (`codex exec`).
//!
//! Runs non-interactively via `exec`; the trailing `-` makes it read the
//! prompt (skills prepended) from stdin. `--skip-git-repo-check` lets flows
//! target files outside a git repository (docs, slides, …).
//!
//! Codex's sandbox lets the agent read the whole disk and write only to its
//! work folder, `--add-dir` folders and the temp folder, so a read-only
//! folder is simply never passed to `--add-dir`: the operating system's
//! sandbox (Seatbelt, Landlock, the Windows sandbox) keeps it read-only.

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

    /// Codex has no command allowlist: under `edits` its sandbox lets the
    /// agent run any command (writing only where the sandbox allows).
    fn command_rule_gap(&self, _pattern: &str, autonomy: Autonomy) -> Option<String> {
        (autonomy == Autonomy::Edits).then(|| {
            "OpenAI Codex CLI doesn't read allow_commands: under edits it may run any command inside its sandbox".to_string()
        })
    }

    fn read_only_gap(
        &self,
        dir: &std::path::Path,
        req: &AgentRequest,
        workdir: &std::path::Path,
    ) -> Option<String> {
        if req.autonomy == Autonomy::Plan {
            return None; // the read-only sandbox writes nowhere
        }
        if req.autonomy == Autonomy::Full {
            return Some("with full autonomy Codex runs without its sandbox".into());
        }
        let writable = std::iter::once(workdir).chain(req.add_dirs.iter().map(|d| d.as_path()));
        for w in writable {
            if dir.starts_with(w) {
                return Some(format!(
                    "it is inside {}, which Codex lets the agent write to",
                    w.display()
                ));
            }
        }
        if in_temp(dir) {
            return Some(
                "it is inside the temp folder, which Codex lets the agent write to".into(),
            );
        }
        None
    }

    fn build(&self, req: &AgentRequest) -> Spec {
        // `exec`'s options come first; resuming is its subcommand:
        // `codex exec <options> resume <id|--last> -`.
        let mut args = vec!["exec".to_string()];
        args.push("--skip-git-repo-check".to_string());
        push_opt(&mut args, "--model", req.model.as_deref());
        args.push("--sandbox".into());
        args.push(sandbox(req.autonomy).into());
        // Read-only folders stay off this list: Codex can read them anyway.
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
            env: vec![],
        }
    }
}

/// Is `dir` inside a temp folder Codex's sandbox leaves writable (`/tmp`,
/// `$TMPDIR`)? Judged as written and as resolved (macOS: `/tmp` is a link).
fn in_temp(dir: &std::path::Path) -> bool {
    let canon = |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let real = canon(dir);
    [std::env::temp_dir(), std::path::PathBuf::from("/tmp")]
        .iter()
        .flat_map(|t| [t.clone(), canon(t)])
        .any(|t| dir.starts_with(&t) || real.starts_with(&t))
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
    fn read_only_folders_stay_off_the_writable_list() {
        use std::path::{Path, PathBuf};
        let ro = PathBuf::from("/srv/auto-test-ref");
        let mut req = AgentRequest {
            add_dirs: vec![PathBuf::from("/srv/out")],
            read_only_dirs: vec![ro.clone()],
            ..Default::default()
        };
        let spec = Codex.build(&req);
        assert!(!spec.args.iter().any(|a| a.contains("auto-test-ref")));
        assert_eq!(Codex.read_only_gap(&ro, &req, Path::new("/w")), None);
        // Inside a folder it may write to, or with no sandbox: not enforced.
        assert!(Codex
            .read_only_gap(&ro, &req, Path::new("/srv"))
            .is_some_and(|w| w.contains("inside /srv")));
        assert!(Codex
            .read_only_gap(Path::new("/srv/out/x"), &req, Path::new("/w"))
            .is_some());
        assert!(Codex
            .read_only_gap(&std::env::temp_dir().join("x"), &req, Path::new("/w"))
            .is_some_and(|w| w.contains("temp")));
        req.autonomy = Autonomy::Full;
        assert!(Codex.read_only_gap(&ro, &req, Path::new("/w")).is_some());
    }

    #[test]
    fn allowed_commands_are_not_read_and_cost_is_not_reported() {
        assert!(Codex
            .command_rule_gap("git status*", Autonomy::Edits)
            .is_some_and(|w| w.contains("any command")));
        assert_eq!(Codex.command_rule_gap("git status*", Autonomy::Plan), None);
        assert_eq!(Codex.command_rule_gap("git status*", Autonomy::Full), None);
        // Tokens, but no price.
        assert!(Codex.supports_structured() && !Codex.reports_cost());
    }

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
