//! What a prompt is told besides its task: the skills preamble, shell
//! rules, targets and large files.

use super::*;

/// Build the system preamble that loads every skill of the flow.
pub fn skills_preamble(skills: &[&Skill]) -> Option<String> {
    if skills.is_empty() {
        return None;
    }
    let mut text = String::from(
        "# Loaded skills\n\nThe following skills are loaded for this task. Follow their \
         instructions and conventions closely; they take precedence over general habits.\n",
    );
    for skill in skills {
        text.push_str(&format!("\n## Skill: {}\n", skill.name));
        if !skill.description.is_empty() {
            text.push_str(&format!("_{}_\n", skill.description));
        }
        if let Some(dir) = &skill.dir {
            text.push_str(&format!(
                "Resources for this skill live in `{}` (read them; don't change them).\n",
                dir.display()
            ));
        }
        text.push('\n');
        text.push_str(skill.body.trim());
        text.push('\n');
    }
    Some(text)
}

/// What a prompt is told besides its task.
#[derive(Default, Clone)]
pub(super) struct Extras<'a> {
    pub(super) note: Option<&'a str>,
    pub(super) outputs: &'a [PathBuf],
    pub(super) read_only: &'a [PathBuf],
    /// The shell commands the agent may run, when its CLI refuses the rest
    /// in a headless run (`None`: nothing to say).
    pub(super) commands: Option<Vec<String>>,
    /// KAT: findings from the previous chain link.
    pub(super) findings: Option<&'a str>,
    /// KAT: how to hand findings to the next link (the last step only).
    pub(super) produce: Option<&'a str>,
    /// Large files in the work folder, with their sizes: an agent that
    /// doesn't know a file is large reads it whole (a 140 KB log fills its
    /// context and the prompt cache).
    pub(super) large: &'a [(String, u64)],
    /// The first step of a link that continues a conversation: what auto
    /// already told the agent there. A section found in it word for word
    /// is replaced by one line saying it still applies.
    pub(super) said: Option<&'a str>,
}

/// The shell commands to list in the prompt: under `edits`, a CLI that
/// reads `allow_commands` (`refuses`: Claude Code, Copilot, Gemini) refuses
/// every command that isn't allowed (or read-only) because nobody can
/// approve it, so the agent should know before it tries. Codex's sandbox
/// allows commands, `plan` allows none, `full` allows all. An agent with no
/// shell at all (its CLI narrows tools and the flow's `tools` leave out
/// `shell`) gets no rules: they would cost tokens on every turn and
/// describe commands it can't run.
pub(super) fn shell_rules(
    refuses: bool,
    autonomy: Autonomy,
    allowed: &[String],
    no_shell: bool,
) -> Option<Vec<String>> {
    (refuses && autonomy == Autonomy::Edits && !no_shell).then(|| allowed.to_vec())
}

/// The most targets a prompt lists by name; past that, the rest are in
/// the file `AUTO_TARGETS_FILE` names (see `exec::env_for`).
pub const PROMPT_TARGETS_MAX: usize = 50;

/// Append the target list (unless the template already placed it, and at
/// most [`PROMPT_TARGETS_MAX`] of it), the
/// expected outputs, read-only folders, allowed commands and the optional
/// user note.
pub(super) fn finish_prompt(rendered: &str, targets: &[PathBuf], extras: &Extras) -> String {
    let Extras {
        note,
        outputs,
        read_only,
        commands,
        findings,
        produce,
        large,
        said,
    } = extras;
    // Already in the conversation, word for word: not sent again.
    let told = |block: &str| said.is_some_and(|s| s.contains(block.trim()));
    let mut still_apply: Vec<&str> = Vec::new();
    let mut text = rendered.trim_end().to_string();
    let mentions_all = targets
        .iter()
        .all(|t| text.contains(&t.display().to_string()));
    if !targets.is_empty() && !mentions_all {
        text.push_str("\n\n# Target files\n\nApply this to:\n");
        for t in targets.iter().take(PROMPT_TARGETS_MAX) {
            text.push_str(&format!("- {}\n", t.display()));
        }
        if targets.len() > PROMPT_TARGETS_MAX {
            text.push_str(&format!(
                "- … and {} more: the whole list, one file per line, is in the file named by the \
                 AUTO_TARGETS_FILE environment variable\n",
                targets.len() - PROMPT_TARGETS_MAX
            ));
        }
    }
    if !outputs.is_empty() {
        text.push_str("\n\n# Expected output\n\nThis task must produce (auto checks each one exists afterwards):\n");
        for o in outputs.iter() {
            text.push_str(&format!("- {}\n", o.display()));
        }
    }
    if !large.is_empty() {
        let mut block = String::from(
            "\n\n# Large files\n\nThese files are large: search them, or read only the lines you need, \
             rather than reading them whole.\n",
        );
        for (path, bytes) in large.iter() {
            block.push_str(&format!("- {path} ({})\n", human_size(*bytes)));
        }
        if told(&block) {
            still_apply.push("large-file list");
        } else {
            text.push_str(&block);
        }
    }
    if !read_only.is_empty() {
        text.push_str(
            "\n\n# Read-only folders\n\nYou may read these folders, but do not create, change, \
             move or delete anything in them:\n",
        );
        for d in read_only.iter() {
            text.push_str(&format!("- {}\n", d.display()));
        }
    }
    if let Some(allowed) = commands {
        let block = shell_block(allowed, large.is_empty());
        if told(&block) {
            still_apply.push("shell-command rules");
        } else {
            text.push_str(&block);
        }
    }
    // KAT: what the previous chain link found (data, already fenced).
    if let Some(found) = findings.filter(|f| !f.trim().is_empty()) {
        text.push_str(&format!("\n\n{}", found.trim_end()));
        text.push('\n');
    }
    if let Some(note) = note.filter(|n| !n.trim().is_empty()) {
        text.push_str(&format!(
            "\n\n# Additional instructions\n\n{}\n",
            note.trim()
        ));
    }
    // KAT: how to hand this step's findings to the next link.
    if let Some(how) = produce.filter(|p| !p.trim().is_empty()) {
        text.push_str(&format!("\n\n{}", how.trim_end()));
        text.push('\n');
    }
    if !still_apply.is_empty() {
        let (what, verb) = match still_apply.as_slice() {
            [one] => (one.to_string(), "applies"),
            many => (many.join(" and the "), "apply"),
        };
        text.push_str(&format!(
            "\n\nThe {what} from your previous task in this conversation still {verb}.\n"
        ));
    }
    // Give the agent a way to fail the step honestly instead of reporting
    // success with nothing done.
    // Work that is done but couldn't be tested by the agent is not a
    // failure: checking the result is the flow's `check`, and a headless
    // run often refuses the agent's own test command.
    let failed = format!(
        "\n\nIf you could not complete the task (missing input, impossible request, a required step failed), \
         end your reply with a final line `{} <short reason>` so the run is reported as failed. \
         If you did the work but could not test it yourself (for example, a command was refused), \
         don't add that line: say in your reply what you could not test.\n",
        crate::exec::FAILED_MARKER
    );
    if told(&failed) {
        text.push_str(&format!(
            "\n\nAs before: if you could not complete this task, end your reply with a final line `{} <short reason>`.\n",
            crate::exec::FAILED_MARKER
        ));
    } else {
        text.push_str(&failed);
    }
    text
}

/// The shell-command rules (`no_large_list`: no large-files section says
/// how to read a large file).
fn shell_block(allowed: &[String], no_large_list: bool) -> String {
    let mut text = String::from(
        "\n\n# Shell commands\n\nThis run is headless: nobody can approve a command, so one that \
         isn't allowed is refused, and each refusal wastes a turn. Read and search files with your file \
         tools, not `cat`, `grep` or `find`",
    );
    // A large-files section already says how to read those.
    if no_large_list {
        text.push_str(
            ", and don't read a large file (a log, a data file) whole: search it, or read only the lines you need",
        );
    }
    text.push_str(
        ". Run one plain command per call: a command with `|`, `;`, \
         `&&`, `$(…)`, a variable or a loop needs every part allowed, and output redirected (`>`, `2>`) \
         to a file outside the folders you were given, `/tmp` included, is refused. Simple read-only \
         commands such as `ls` or `wc` usually work.",
    );
    if allowed.is_empty() {
        text.push_str(" No other commands are allowed.\n");
    } else {
        text.push_str(" Besides those, you may run commands matching (`*` = anything):\n");
        for a in allowed {
            text.push_str(&format!("- `{a}`\n"));
        }
    }
    text.push_str(
        "If the task needs another command, don't work around the refusal: say which command, and why, in your reply.\n",
    );
    text
}
