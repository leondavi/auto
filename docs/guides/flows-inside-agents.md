# Flows inside your agents

Every agent CLI has its own way to save commands. auto doesn't replace them — it **writes your flows into each of them**, so the same flow works from auto, in CI, *and* as a native command inside your agent.

```bash
auto export                      # every flow, for every agent, into this project
auto export polish_docs --to claude,gemini
auto export --user               # install in your home folder instead (all projects)
```

| Agent | Your flow becomes | Use it as | Skills go to |
|---|---|---|---|
| Claude Code | `.claude/commands/<flow>.md` | `/<flow> notes.md` | `.claude/skills/` |
| GitHub Copilot | `.github/prompts/<flow>.prompt.md` | `/<flow>` in Copilot Chat | `.github/skills/` |
| Gemini CLI | `.gemini/commands/<flow>.toml` | `/<flow> notes.md` | `.gemini/skills/` |
| Codex CLI | `.codex/prompts/<flow>.md` (with `--user`: `~/.codex/prompts/`) | `/prompts:<flow> notes.md` | `.agents/skills/` |

- `{{path}}` and `{{files}}` become each agent's own argument syntax (`$1`/`$ARGUMENTS`, `{{args}}`, `${input:path}`).
- **Variables** declared in the flow (`"vars"`) follow the file as arguments. In Claude Code and Codex the file is `$1` and the variables are `$2`, `$3` and so on, in the order they're declared: `/build_deck notes.md deck.html`. Copilot asks for each one by name (`${input:out}`). Gemini passes everything as one `{{args}}` string, so the command ends with a note listing the arguments in order. The `argument-hint` shows the order too (`<file> <out> [theme]`).
- `{{skill_dir:<name>}}` points at the exported skill folder (e.g. `.claude/skills/deck-style`).
- Skills are written as standard `SKILL.md` folders, with any resource files copied alongside.
- Existing files are never overwritten unless you pass `--force`; `--dry-run` shows what would be written.
- `--link` symlinks skill folders to their source instead of copying them, so the exported copy can't drift. On Windows, symlinks need Developer Mode.
- `--check` writes nothing. It lists exported files that are missing or differ from what auto would write now, and exits with an error if there are any, which is useful in CI.
- Codex reads custom prompts only from `~/.codex/prompts/`; export with `--user` to install them there.

In the UI, select a flow on the **Flows** tab and press `x`: choose *this project* or *all my projects*.

Commit the exported folders to share flows with teammates who use any of these agents — no auto install needed on their side.
