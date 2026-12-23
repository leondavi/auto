//! `auto handover next`: the exact next steps for whoever runs it — the one
//! entry point that works the same for every agent and for people.

use std::path::Path;

use super::state::{Party, Stage, State};

/// Which side is asking: `source`, `target`, or decided by the stage.
pub fn role(state: &State, asked: Option<&str>) -> &'static str {
    match asked {
        Some("source") => "source",
        Some("target") => "target",
        _ => match state.stage {
            Stage::Draft => "source",
            Stage::Released if state.questions.open > 0 && is_source_here(state) => "source",
            _ => "target",
        },
    }
}

/// Is the caller the source agent (same session id as recorded)?
fn is_source_here(state: &State) -> bool {
    let me = whoami();
    me.session.is_some() && me.session == state.from.session
}

/// The agent this command runs inside, from the variables agents pass to the
/// commands they run (Claude: `CLAUDE_CODE_SESSION_ID`, `CLAUDE_PID`). An
/// agent auto started (`AUTO_DEPTH` above 0) that none of them names is an
/// `agent`, never a person: only a person may `--allow` or `--waive`.
pub fn whoami() -> Party {
    let cwd = std::env::current_dir()
        .map(|d| d.display().to_string())
        .unwrap_or_default();
    whoami_from(
        |k| std::env::var(k).ok().filter(|v| !v.is_empty()),
        crate::exec::depth(),
        &cwd,
    )
}

/// [`whoami`], from these variables, nesting depth and folder.
pub(super) fn whoami_from(var: impl Fn(&str) -> Option<String>, depth: u32, cwd: &str) -> Party {
    if let Some(id) = var("CLAUDE_CODE_SESSION_ID") {
        return Party {
            brand: "claude".into(),
            resume: Some(format!("cd {} && claude --resume {id}", shell_quote(cwd))),
            session: Some(id),
            pid: var("CLAUDE_PID").and_then(|p| p.parse().ok()),
        };
    }
    let agent = var("AI_AGENT").unwrap_or_default().to_ascii_lowercase();
    let brand = if var("CLAUDECODE").is_some() || agent.contains("claude") {
        "claude"
    } else if agent.contains("codex")
        || var("CODEX_SANDBOX").is_some()
        || var("CODEX_HOME").is_some() && var("CODEX_THREAD_ID").is_some()
    {
        "codex"
    } else if agent.contains("gemini") || var("GEMINI_CLI").is_some() {
        "gemini"
    } else if agent.contains("copilot") || var("COPILOT_CLI").is_some() {
        "copilot"
    } else if depth > 0 {
        "agent"
    } else {
        "person"
    };
    let session = var("CODEX_THREAD_ID").filter(|_| brand == "codex");
    Party {
        brand: brand.into(),
        resume: session
            .as_ref()
            .map(|id| format!("cd {} && codex resume {id}", shell_quote(cwd))),
        session,
        pid: None,
    }
}

fn shell_quote(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-~".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// The steps to follow, as plain text an agent or a person can act on.
pub fn text(state: &State, repo: &Path, asked: Option<&str>) -> String {
    let dir = super::state::dir(repo, &state.id);
    let rel = |name: &str| {
        let p = dir.join(name);
        p.strip_prefix(repo).unwrap_or(&p).display().to_string()
    };
    let id = state.label();
    let failing: Vec<String> = (if state.stage == super::state::Stage::Draft {
        &state.release
    } else {
        &state.accept
    })
    .iter()
    .filter(|s| !s.ok)
    .flat_map(|s| s.problems.iter().map(move |p| format!("  - {}: {p}", s.id)))
    .collect();
    let fix = if failing.is_empty() {
        String::new()
    } else {
        format!(
            "\nStill failing from the last check:\n{}\n",
            failing.join("\n")
        )
    };
    match (state.stage, role(state, asked)) {
        (Stage::Cancelled, _) => format!("Handover {id} was cancelled. Nothing to do."),
        (Stage::Accepted, _) => format!(
            "Handover {id} is accepted by {}. The target owns the work now.{}",
            state.to.as_ref().map_or("the target".to_string(), |t| t.brand.clone()),
            state.from.resume.as_ref().map(|r| format!("\nThe source conversation: {r}")).unwrap_or_default()
        ),
        (Stage::Draft, _) => format!(
            "You are handing over this work (handover {id}). Steps:\n\
1. Fill every section of {brief} — replace each <placeholder>. Number open tasks `T1`, `T2`, …\n\
2. Make sure your work is saved: commit it, or list every changed or untracked file under \"Changed files\".\n\
3. Run each \"How to verify\" command yourself and record its result: `- \\`cmd\\` — expect: exit 0 — result: exit 0`. If you aren't allowed to run one, write `result: not run (why)` — the target will run it.\n\
4. Running jobs: list each under \"Running processes\" (pid, command, log, status, stop, done when, then). If you started it in your own shell, restart it with `auto handover detach --name NAME --log FILE -- <command>` so it survives your session.\n\
5. No secrets in the brief.\n\
6. Run `auto handover check --id {id}` and fix every problem until it passes. Passing releases the handover.\n\
7. Then stop working on it and tell the user, word for word: \"Handover {id} is released. In the other agent, say: take over {id} with auto — or run `auto takeover {id}` there.\"{fix}",
            brief = rel("brief.md"),
        ),
        (Stage::Released, "source") => format!(
            "The target asked questions (handover {id}). Answer each in {answers}, one line each: `- Q1: <answer>`.\n\
Then run `auto handover check --id {id} --stage accepted` to see if anything is still open.{fix}",
            answers = rel("answers.md"),
        ),
        (Stage::Released, _) => format!(
            "You are taking over this work (handover {id}, from {from}). Steps:\n\
1. Read {brief} completely. Where the repository and the brief disagree, trust the repository.\n\
2. Write {acc} with these sections:\n\
   ## Understanding — the goal, the current state and your first step, in your own words. Quote the brief version you read: brief_sha {sha} (auto's fingerprint of the brief — not a git hash; just copy it).\n\
   ## Verification — run each \"How to verify\" command and record what you got.\n\
   ## Processes — for each running process: check it (alive? log moving?) and write `- <name>: owner: me` (or `None`).\n\
   ## Questions — anything unclear, one per line `- Q1: …` (add `assumption: …` if you'll proceed on an assumption), or `None`.\n\
   ## Tasks — each open task `T1`, `T2`, … and how you'll handle it.\n\
3. Run `auto handover check --id {id}` and fix every problem until it passes. Passing accepts the handover — then continue with the first task.{fix}",
            from = state.from.brand,
            brief = rel("brief.md"),
            acc = rel("acceptance.md"),
            sha = state.brief_sha.as_deref().map(|s| &s[..7.min(s.len())]).unwrap_or("?"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::whoami_from;

    #[test]
    fn an_agent_auto_started_is_never_a_person() {
        let none = |_: &str| None;
        // Run by hand: a person.
        assert_eq!(whoami_from(none, 0, "/r").brand, "person");
        // Started by auto (a custom agent, or a CLI that names itself in no
        // variable): an agent, so it can't --allow or --waive.
        assert_eq!(whoami_from(none, 1, "/r").brand, "agent");
        // A CLI that does name itself is still known by name.
        let claude = |k: &str| (k == "CLAUDECODE").then(|| "1".to_string());
        assert_eq!(whoami_from(claude, 1, "/r").brand, "claude");
    }
}
