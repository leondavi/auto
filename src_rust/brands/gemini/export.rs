//! Gemini CLI's native format: TOML custom commands in `.gemini/commands/`
//! and skills in `.gemini/skills/<name>/SKILL.md`.

use crate::export::{toml_multiline, toml_string, CommandDoc, NativeFile, NativeLayout};

pub const LAYOUT: NativeLayout = NativeLayout {
    commands: ".gemini/commands",
    user_commands: Some(".gemini/commands"),
    skills: ".gemini/skills",
    user_skills: Some(".gemini/skills"),
};

/// `/<flow> <files…>`: Gemini passes everything typed after the command as
/// `{{args}}`, so both `{{path}}` and `{{files}}` map to it.
pub fn render(cmd: &CommandDoc) -> NativeFile {
    let body = cmd.body_with("{{args}}", "{{args}}");
    NativeFile {
        file_name: format!("{}.toml", cmd.name),
        content: format!(
            "# Exported from auto (flow '{}').\ndescription = {}\nprompt = {}\n",
            cmd.name,
            toml_string(&cmd.description),
            toml_multiline(&body)
        ),
    }
}
