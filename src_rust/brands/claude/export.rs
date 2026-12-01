//! Claude Code's native format: slash commands in `.claude/commands/` and
//! skills in `.claude/skills/<name>/SKILL.md`.

use crate::export::{positional, yaml_value, CommandDoc, NativeFile, NativeLayout};

pub const LAYOUT: NativeLayout = NativeLayout {
    commands: ".claude/commands",
    user_commands: Some(".claude/commands"),
    skills: ".claude/skills",
    user_skills: Some(".claude/skills"),
};

/// `/<flow> <files…>`: `$1` is the first argument, `$ARGUMENTS` all of them.
pub fn render(cmd: &CommandDoc) -> NativeFile {
    let mut front = format!(
        "---\ndescription: {}\nargument-hint: {}\n",
        yaml_value(&cmd.description),
        yaml_value(&if cmd.vars.is_empty() {
            "<file> [more files…]".to_string()
        } else {
            cmd.argument_hint()
        })
    );
    if let Some(model) = &cmd.model {
        front.push_str(&format!("model: {}\n", yaml_value(model)));
    }
    if !cmd.allow_commands.is_empty() {
        // `git *` → `Bash(git:*)` (Claude's prefix form); others verbatim.
        let tools: Vec<String> = cmd
            .allow_commands
            .iter()
            .map(
                |p| match p.strip_suffix(" *").or_else(|| p.strip_suffix('*')) {
                    Some(prefix) if !prefix.contains('*') => {
                        format!("Bash({}:*)", prefix.trim_end())
                    }
                    _ => format!("Bash({p})"),
                },
            )
            .collect();
        front.push_str(&format!("allowed-tools: {}\n", tools.join(", ")));
    }
    front.push_str("---\n\n");
    NativeFile {
        file_name: format!("{}.md", cmd.name),
        content: front + &cmd.render_body(&positional(cmd, LAYOUT.skills)),
    }
}
