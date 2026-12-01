//! GitHub Copilot's native format: prompt files in `.github/prompts/` and
//! skills in `.github/skills/` (user-wide: `~/.copilot/skills`).
//! Prompt files are project-scoped, so there is no user-wide command folder.

use crate::export::{yaml_value, ArgSyntax, CommandDoc, NativeFile, NativeLayout};

pub const LAYOUT: NativeLayout = NativeLayout {
    commands: ".github/prompts",
    user_commands: None,
    skills: ".github/skills",
    user_skills: Some(".copilot/skills"),
};

/// `<flow>.prompt.md` in agent mode; targets come from `${input:…}` prompts.
pub fn render(cmd: &CommandDoc) -> NativeFile {
    let mut front = format!(
        "---\ndescription: {}\nmode: agent\n",
        yaml_value(&cmd.description)
    );
    if let Some(model) = &cmd.model {
        front.push_str(&format!("model: {}\n", yaml_value(model)));
    }
    front.push_str("---\n\n");
    NativeFile {
        file_name: format!("{}.prompt.md", cmd.name),
        content: front
            + &cmd.render_body(&ArgSyntax {
                path: "${input:path}",
                files: "${input:files}",
                // Copilot prompt files prompt for named inputs: ${input:name:hint}
                var: &|_, v| {
                    if v.description.is_empty() {
                        format!("${{input:{}}}", v.name)
                    } else {
                        format!("${{input:{}:{}}}", v.name, v.description.replace('}', ")"))
                    }
                },
                skills_dir: LAYOUT.skills,
            }),
    }
}
