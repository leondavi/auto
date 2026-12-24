//! GitHub Copilot CLI (`copilot`).
//!
//! Copilot runs non-interactively when its prompt is piped in, so the
//! prompt (with skills prepended — there is no system-prompt flag) goes on
//! stdin. `edits` allows the file-writing tool; `full` allows every tool,
//! path and URL. `-s` (`--silent`) makes it print only the agent's reply,
//! without its usage stats, so that is what auto reads as the final message.
//!
//! It reports no cost. Copilot CLI 1.0.115 already has
//! `--usage-output-file <file>` ("final usage statistics as JSON": AI
//! credits, premium requests, and tokens per model and per agent) and
//! `--output-format json` (JSON lines), a possible follow-up for tokens and
//! `--max-cost`. Neither layout is documented, and reading one needs a
//! signed-in run, so auto doesn't use them yet.

mod export;

use super::{push_opt, AgentRequest, Brand, Spec};
use crate::config::Autonomy;
use crate::export::{CommandDoc, NativeFile, NativeLayout};

pub struct Copilot;

const NAME: &str = "GitHub Copilot CLI";

impl Brand for Copilot {
    fn id(&self) -> &str {
        "copilot"
    }

    fn display_name(&self) -> &str {
        NAME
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

    fn reads_allow_commands(&self) -> bool {
        true
    }

    fn command_rule_gap(&self, pattern: &str, autonomy: Autonomy) -> Option<String> {
        (autonomy == Autonomy::Edits)
            .then(|| shell_rule(pattern).1)
            .flatten()
    }

    fn build(&self, req: &AgentRequest) -> Spec {
        // Only the reply, no stats after it.
        let mut args = vec!["-s".to_string()];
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
        let mut rules: Vec<String> = Vec::new();
        for rule in req.allow_commands.iter().filter_map(|p| shell_rule(p).0) {
            // `cargo test *` and `cargo test` are one rule for Copilot.
            if !rules.contains(&rule) {
                args.push("--allow-tool".into());
                args.push(rule.clone());
                rules.push(rule);
            }
        }
        super::session::apply("copilot", req, &mut args);
        args.extend(req.extra_args.iter().cloned());
        Spec {
            args,
            stdin: Some(req.full_prompt()),
            env: vec![],
        }
    }
}

/// Programs Copilot names together with the word after them (`git status`,
/// `npx vitest`, `git -C`), as its own command matcher does; any other
/// program is named alone, as typed (`python3`, `./check.sh`). For `git`,
/// a leading `--no-pager` is skipped.
const STEMS: &[&str] = &[
    "git", "gh", "glab", "npm", "npx", "yarn", "pnpm", "cargo", "go", "composer", "pip", "pipenv",
    "poetry", "conda", "mvn", "gradle", "gradlew", "dotnet", "bundle", "swift", "sbt", "flutter",
    "mix", "cabal", "stack",
];

/// The Copilot rule for an `allow_commands` pattern, and how it differs
/// from the pattern (for the warning; `None` when it allows no more).
///
/// Copilot names a command by its program, or by its program and the next
/// word for the [`STEMS`]; `shell(name)` must equal that name, and
/// `shell(name:*)` also allows anything starting with `name `. No globs.
/// So `git status*` becomes `shell(git status)` (`git push` stays
/// refused), `git *` becomes `shell(git:*)`, and `python -m pytest *`
/// becomes `shell(python)`, which allows every python command: wider, so
/// it is warned about. A program that is itself a pattern (`*check.sh`)
/// gets no rule at all: refused, never widened.
fn shell_rule(pattern: &str) -> (Option<String>, Option<String>) {
    // Leading `NAME=value` words set the environment; the program comes
    // after them (`GAME_SMOKE=1 godot *` → `shell(godot)`).
    let words: Vec<&str> = super::command_words(pattern).collect();
    let Some((&head, mut rest)) = words.split_first() else {
        return (None, None);
    };
    let wider = |name: &str| {
        format!("{NAME} can match only \"{name}\", so it allows every \"{name} …\" command")
    };
    if super::is_glob(head) {
        let why = format!(
            "{NAME} can't match a program name that is a pattern — no rule given, so the command is refused"
        );
        return (None, Some(why));
    }
    if !STEMS.contains(&head) {
        let gap = (!super::only_any(rest)).then(|| wider(head));
        return (Some(format!("shell({head})")), gap);
    }
    if head == "git" && rest.first() == Some(&"--no-pager") {
        rest = &rest[1..];
    }
    let Some((&sub, after)) = rest.split_first() else {
        return (Some(format!("shell({head})")), None);
    };
    // `test*` keeps `test` (narrower: `mix test.watch` stays refused).
    let literal = sub.trim_end_matches('*');
    if literal.is_empty() || super::is_glob(literal) {
        let gap = (sub != "*" || !after.is_empty()).then(|| wider(head));
        return (Some(format!("shell({head}:*)")), gap);
    }
    let name = format!("{head} {literal}");
    let gap = (!super::only_any(after)).then(|| wider(&name));
    (Some(format!("shell({name})")), gap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_commands_match_as_copilot_names_them() {
        let quiet = |p: &str, want: &str| {
            assert_eq!(shell_rule(p), (Some(want.to_string()), None), "{p}");
        };
        quiet("git status*", "shell(git status)");
        quiet("git diff *", "shell(git diff)");
        quiet("npm test", "shell(npm test)");
        quiet("git *", "shell(git:*)");
        quiet("git -C *", "shell(git -C)");
        quiet("git --no-pager log *", "shell(git log)");
        quiet("npx vitest *", "shell(npx vitest)");
        quiet("mix test*", "shell(mix test)");
        quiet("cargo test *", "shell(cargo test)");
        quiet("A=1 B_2=x cargo test*", "shell(cargo test)");
        quiet("make *", "shell(make)");
        quiet("GAME_SMOKE=1 godot *", "shell(godot)");
        quiet("GAME_SHOT=* godot *", "shell(godot)");
        quiet("./check.sh *", "shell(./check.sh)");
        // Wider than asked: allowed, and said.
        let wide = |p: &str, want: &str, name: &str| {
            let (rule, gap) = shell_rule(p);
            assert_eq!(rule.as_deref(), Some(want), "{p}");
            let gap = gap.unwrap_or_default();
            assert!(
                gap.contains(&format!("every \"{name} …\" command")),
                "{gap}"
            );
        };
        wide("poetry run pytest *", "shell(poetry run)", "poetry run");
        wide("python -m pytest *", "shell(python)", "python");
        wide("git -C * log *", "shell(git -C)", "git -C");
        wide("auto handover *", "shell(auto)", "auto");
        wide("git t?g *", "shell(git:*)", "git");
        // A program that is a pattern: no rule (refused), and said.
        let (rule, gap) = shell_rule("*check.sh *");
        assert_eq!(rule, None);
        assert!(gap.is_some_and(|g| g.contains("refused")));

        let req = AgentRequest {
            allow_commands: vec!["git status*".into(), "*check.sh *".into()],
            autonomy: Autonomy::Edits,
            ..Default::default()
        };
        let args = Copilot.build(&req).args;
        assert!(args.contains(&"shell(git status)".to_string()), "{args:?}");
        assert!(!args
            .iter()
            .any(|a| a == "shell(git)" || a.contains("check")));
        assert!(Copilot
            .command_rule_gap("python -m pytest *", Autonomy::Edits)
            .is_some());
        assert!(Copilot
            .command_rule_gap("make *", Autonomy::Edits)
            .is_none());
        // `full` allows every command anyway.
        assert!(Copilot
            .command_rule_gap("python -m pytest *", Autonomy::Full)
            .is_none());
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
        // The reply only, without the stats footer.
        assert_eq!(spec.args.first().map(String::as_str), Some("-s"));
    }
}
