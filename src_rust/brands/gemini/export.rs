//! Gemini CLI's native format: TOML custom commands in `.gemini/commands/`
//! and skills in `.gemini/skills/<name>/SKILL.md`.

use crate::export::{toml_multiline, toml_string, ArgSyntax, CommandDoc, NativeFile, NativeLayout};

pub const LAYOUT: NativeLayout = NativeLayout {
    commands: ".gemini/commands",
    user_commands: Some(".gemini/commands"),
    skills: ".gemini/skills",
    user_skills: Some(".gemini/skills"),
};

/// `/<flow> <files…>`: Gemini passes everything typed after the command as
/// `{{args}}`, so both `{{path}}` and `{{files}}` map to it.
pub fn render(cmd: &CommandDoc) -> NativeFile {
    // Gemini passes everything after the command as one {{args}} string, so
    // variables are named in the argument guide the body ends with.
    let body = cmd.render_body(&ArgSyntax {
        path: if cmd.vars.is_empty() {
            "{{args}}"
        } else {
            "<file>"
        },
        files: "{{args}}",
        var: &|_, v| format!("<{}>", v.name),
        skills_dir: LAYOUT.skills,
    });
    let body = if cmd.vars.is_empty() {
        body
    } else {
        format!("{body}\nThe arguments given were: {{{{args}}}}\n")
    };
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
