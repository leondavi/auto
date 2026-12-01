# Flow format

## Flow — `flows/<name>.json`

The file name is the flow's name (`auto <name>`).

```json
{
  "description": "Two passes over your docs: proofread, then tighten",
  "prompts": ["proofread", "tighten"],
  "skills": ["friendly-docs"],
  "files": ["docs/**/*.md", "README.md"],
  "mode": "sequential",
  "brand": "claude",
  "model": "opus",
  "autonomy": "edits",
  "workdir": ".",
  "extra_args": [],
  "retries": 1,
  "fallback": ["codex", "gemini"],
  "timeout": 600,
  "check": "npx markdownlint-cli2 \"$AUTO_TARGETS\""
}
```

| Field | Default | Meaning |
|---|---|---|
| `description` | — | One line, shown in listings and exports. |
| `prompts` | *required* | Prompt names (files in `prompts/`), or inline text: `{"inline": "…"}`. |
| `skills` | `[]` | Skill names, loaded before the prompts. |
| `files` | `[]` | Default targets: paths, folders or globs. `--path` replaces them. |
| `mode` | `combined` | `combined`: all prompts in one agent run. `sequential`: one run per prompt, in order; stops at the first failure. |
| `brand` | config `default_brand` | Agent to use. |
| `model` | brand setting | Model passed to the agent. |
| `autonomy` | config `autonomy` | `plan` (read-only) · `edits` (may edit files) · `full` (may run any tool). |
| `workdir` | current folder | Folder the agent runs in. |
| `extra_args` | `[]` | Extra arguments for the agent CLI. |
| `retries` | `0` | Extra attempts per agent after a failure. |
| `fallback` | `[]` | Agents to try next, in order. |
| `timeout` | none | Seconds before an agent step is stopped. |
| `check` | none | Shell command that must pass afterwards; runs in the work folder with `AUTO_FLOW` and `AUTO_TARGETS` (newline-separated) set. |

Command-line options always override the flow's values.

## Prompt — `prompts/<name>.md` (or `.txt`, `.prompt`)

```markdown
---
description: One line shown in listings
---
Proofread {{path}}. Fix spelling and grammar only; keep the meaning.
```

| Placeholder | Value |
|---|---|
| `{{path}}` | first target |
| `{{files}}` | all targets, as a bullet list |
| `{{cwd}}` | the work folder |
| `{{flow}}` | the flow name |
| `{{key}}` | value from `--var key=value` |

If a prompt never mentions its targets, auto appends a "Target files" section. If it uses `{{path}}`/`{{files}}` and no target was given, auto stops with a clear message instead of sending an incomplete prompt.

## Skill — `skills/<name>/SKILL.md` or `skills/<name>.md`

```markdown
---
name: friendly-docs
description: Voice and formatting for friendly, skimmable docs
---
# Friendly docs
- Talk to the reader as "you"; keep sentences short.
```

Folder skills may carry extra files (templates, examples); the agent is given read access to the folder. This is the same layout Claude Code, Copilot, Gemini and Codex use, so skills can be shared both ways.
