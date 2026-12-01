//! OpenAI Codex CLI's native format: custom prompts (`/prompts:<flow>`),
//! which Codex loads from `~/.codex/prompts/`, and skills in the shared
//! `.agents/skills/` folder (user-wide: `~/.codex/skills`).
//! In project scope the prompt is written to `.codex/prompts/` for teams to
//! share; copy it to `~/.codex/prompts/` (or export with `--user`) to use it.

use crate::export::{positional, yaml_value, CommandDoc, NativeFile, NativeLayout};

pub const LAYOUT: NativeLayout = NativeLayout {
    commands: ".codex/prompts",
    user_commands: Some(".codex/prompts"),
    skills: ".agents/skills",
    user_skills: Some(".codex/skills"),
};

/// `/prompts:<flow> <files…>`: `$1` first argument, `$ARGUMENTS` all.
pub fn render(cmd: &CommandDoc) -> NativeFile {
    let front = format!(
        "---\ndescription: {}\nargument-hint: {}\n---\n\n",
        yaml_value(&cmd.description),
        yaml_value(&if cmd.vars.is_empty() {
            "FILE [FILE…]".to_string()
        } else {
            cmd.argument_hint()
        })
    );
    NativeFile {
        file_name: format!("{}.md", cmd.name),
        content: front + &cmd.render_body(&positional(cmd, LAYOUT.skills)),
    }
}
