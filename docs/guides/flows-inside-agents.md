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
- Skills are written as standard `SKILL.md` folders, with any resource files copied alongside.
- Existing files are never overwritten unless you pass `--force`; `--dry-run` shows what would be written.
- Codex reads custom prompts only from `~/.codex/prompts/`; export with `--user` to install them there.

In the UI, select a flow on the **Flows** tab and press `x`: choose *this project* or *all my projects*.

Commit the exported folders to share flows with teammates who use any of these agents — no auto install needed on their side.
