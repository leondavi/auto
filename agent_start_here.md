# auto — start here (for AI agents)

You are an AI agent (Claude Code, Copilot CLI, Gemini CLI, Codex or similar) and a user wants you to use **auto**. This page is all you need. (Also available offline: run `auto guide`.)

**auto** runs saved *flows*. A flow is a JSON file naming prompt(s), skills (conventions) and target files. `auto <flow> --path <file>` hands that work to an agent CLI headlessly. The slogan: *set the route once, auto drives the distance.*

Humans use auto through `auto ui` and short commands. You use the same commands, plus `--json` everywhere you need to read results.

---

## 1. Orient yourself (read-only, free)

Run these first. None of them starts an agent or costs money.

```bash
auto --version                 # is auto installed? (else: see "Install" below)
auto list --json               # flows, prompts, skills + the auto home and default agent
auto show <flow> --json        # one flow in full: vars, files, prompt and skill texts, command
auto --scan                    # which agent CLIs are installed
auto config path               # where the settings file is
```

`auto list --json` gives you, per flow: `name`, `description`, `command`, `vars` (with `required`, `default` and `description`), `files` (its default targets), `prompts`, `skills`, `autonomy`, `retries`, `fallback`, `check` and `source` (its file). Pick the flow whose `description` matches the user's request. If none does, see section 4.

## 2. Run a flow

**Always preview first.** `--dry-run` prints the exact prompt and command without running anything:

```bash
auto <flow> --path notes.md --dry-run
```

Then run it, asking for a machine-readable report:

```bash
auto <flow> --path notes.md --json            # report on stdout
auto <flow> --path notes.md --report out.json # report in a file (human output stays on the terminal)
```

| You need | Add |
|---|---|
| a target file, folder or glob (repeatable) | `--path FILE` (`-p`) |
| a value for a `{{name}}` in the prompt | `--var name=value` (required vars are listed by `auto show --json`) |
| one run per file | `--each` |
| several at once | `--jobs 4` (`-j 4`, with `--each`) |
| a specific agent or model | `--brand claude` · `--model opus` |
| resilience | `--retries 1 --fallback codex,gemini` |
| a hard time limit per agent step | `--timeout 600` |
| a label to find the run later | `--tag <name>` (the user's dashboard can filter by it) |
| a pass/fail condition afterwards | `--check "npm test"` |
| read-only behaviour | `--autonomy plan` |

**Honest failure.** Flow prompts end with an instruction to the agent doing the work. If it couldn't complete the task, it ends its reply with `AUTO_FAILED: <reason>`, and auto marks the run failed with that reason. Flows can also declare `"outputs"` (files that must exist afterwards) or `"must_edit": true` (a target must change). A run that "succeeds" without producing them is reported as failed.

Retries and fallback agents receive the previous attempt's failure (for example the check's output), so a retry is a fix, not a redo.

**Chains.** `auto <flow> --then <flow2>`, or a flow file with `"chain": [...]`, runs flows in order. Each link works on the previous one's `outputs` (else the same files), and auto checks every handover. A broken chain exits non-zero; its `--json` has `broken_at`, `reason` and `resume`. Prefer `auto resume <id>` over re-running from scratch, so the links that worked aren't paid for twice. `--recheck` re-verifies a handover you fixed by hand without running the agent. Details: [docs/guides/chains.md](docs/guides/chains.md).

**Cost.** `--max-cost 2` caps a run's spend (in a terminal auto asks whether to raise it; for you, without a terminal, it stops). Use it for chains and big `--each` runs.

**Exit status:** `0` means every run succeeded; non-zero means at least one failed, or the run couldn't start (the message says why). The report is written either way.

**Reading the `--json` report:**

```text
ok                                   true when every unit succeeded
totals.{units, ok, failed, usage}    usage = {input_tokens, output_tokens, cost_usd} when the agent reports it
units[].targets                      the file(s) this unit worked on
units[].ok, units[].brand            outcome and the agent that finished it
units[].attempts[]                   every try in order: brand, attempt number, ok, error
units[].attempts[].steps[].output    the agent's final message (what it did)
units[].attempts[].steps[].error     why it failed (end of stderr, "timed out", …)
units[].attempts[].check             {command, ok, output} when a --check ran
```

Summarise `units[].attempts[-1].steps[-1].output` for the user, and report any unit with `ok: false` together with its error.

Every run is also recorded as `<id>.json` (same shape, plus timing, and the `home` it used) in one per-user history folder: `~/Library/Application Support/auto/runs` on macOS, `~/.local/state/auto/runs` on Linux, or `%LOCALAPPDATA%\auto\runs` on Windows (`AUTO_HISTORY_DIR` overrides it). The user can watch runs live with `auto dashboard`, and you can read those files to see past runs.

## 3. Rules for agents

- **Runs cost money and change files.** A flow starts *another* agent that may edit files. Use `--dry-run` first, and get the user's go-ahead before real runs on many files (`--each` over a big glob) or with `--autonomy full`.
- **Don't start interactive or never-ending commands:**
  - `auto ui` needs a human at the keyboard;
  - `auto dashboard` serves until stopped — tell the user to run it themselves. Only if they ask, use `auto dashboard --background --no-open`: it returns at once, serves for up to 4 hours, and `auto dashboard --stop` ends it;
  - `auto create` asks for approval unless you pass `--yes`.
- **Nesting is limited.** An agent started by auto that runs auto again is one level deeper (`AUTO_DEPTH`). auto refuses beyond 3 levels (`AUTO_MAX_DEPTH`). If you are already running inside an auto flow (`AUTO_FLOW` is set), prefer doing the work yourself over starting another flow.
- **Don't change settings** (`auto config set …`, `auto.config.json`) unless the user asks.
- **Never overwrite** an existing flow, prompt or skill file without the user's approval.

## 4. Create or improve a flow

If no flow fits and the task will be repeated, offer to make one. Write the files yourself — you are already an agent; `auto create` would start another one.

**Where:** the first folder of each kind. `auto list --json` → `home`; folders default to `<home>/flows`, `<home>/prompts` and `<home>/skills`. `auto config get flows_dirs` shows the configured ones; the first wins. `auto new <name>` writes a blank flow and prompt there for you.

**Flow** — `flows/<name>.json` (the file name is the command name):

```json
{
  "description": "One line: what it does and to what",
  "prompts": ["<prompt_name>"],
  "skills": ["<skill-name>"],
  "files": [],
  "vars": { "out": { "required": true, "description": "where to write the result" } },
  "mode": "combined",
  "autonomy": "edits",
  "check": "optional shell command that must pass, e.g. npm test"
}
```

- `mode: "sequential"` runs each prompt as its own pass (draft → review → polish).
- `autonomy`: `plan` (read-only), `edits` (the default), `full` (any tool; avoid).
- `allow_commands: ["python3 *check.py *"]` lets the agent run specific commands without `full`. Under `edits` every other shell command is refused, because nobody can approve it in a headless run. If the flow's agent needs to run a script, list it here. auto reports refused calls as `denied` in the JSON report.
- `outputs: ["{{out}}"]` makes auto verify the files were produced. Use it whenever the flow creates a file.
- `must_edit: true` makes a run fail when no target file changed. Use it whenever the flow edits its targets in place.
- `retries`, `fallback`, `timeout`, `max_cost` and `workdir` (relative to the auto home) are optional.
- For a multi-step job, compose existing flows into a chain (`"chain": ["a", {"flow": "b", "check": "…"}]`) instead of writing one giant flow. Give the producing links `outputs`, and add a link `check` where a bad handover is likely. Validate with `auto show <chain>` and `--dry-run`.

**Prompt** — `prompts/<name>.md`:

```markdown
---
description: One line shown in listings
---
Specific instructions for {{path}}: what to change, what to keep, how to report back.
```

Placeholders: `{{path}}` (first target), `{{files}}` (all targets), `{{cwd}}`, `{{flow}}`, `{{<var>}}` (from `--var`), `{{skill_dir:<skill>}}` (a skill's folder). Checks can use the same placeholders and get `AUTO_TARGETS`, `AUTO_HOME` and `AUTO_VAR_<NAME>` as environment variables.

**Skill** — `skills/<name>/SKILL.md` (front-matter `name`, `description`; durable conventions, not tasks). Reuse existing prompts and skills when they fit.

**Names:** lowercase letters, digits, `_` or `-`. Flows and prompts usually use `snake_case`, skills `kebab-case`.

**Validate before telling the user it's done:**

```bash
auto show <name>                          # ✓/✗ for every prompt and skill it references
auto <name> --path <sample> --dry-run     # the exact prompt the agent would receive
```

Then give the user the one command that runs it: `auto <name> --path <file>`.

## 5. Hand over work (or take it over)

Running low on context or usage, or the user wants another agent to continue? Hand over with a checked brief instead of a summary in chat:

1. `auto handover new --to <brand>` (or follow `auto handover next` if one is open).
2. Fill **every** section of the brief it names (`.auto/handovers/<id>/brief.md`) from what you know: goal, current state, decisions and dead ends, changed files, open tasks `T1…`, how to verify (with the results you got), running processes, gotchas.
3. Start long jobs with `auto handover detach --name N --log F -- <cmd>` so they survive your session.
4. Run `auto handover check` until it passes (released). Then tell the user the handover's short name and what to say: *"Handover amber-otter is released. In the other agent, say: take over amber-otter with auto."* (or run `auto handover --to <brand> --task "<next step>" --json` yourself).

Taking over (the user says *"take over [name] with auto"*): run `auto takeover [name]`. If it lists several handovers, ask the user which one. Then write `acceptance.md` as it says, and `auto handover check` until it passes (accepted). Trust the repository over the brief. Details: [docs/guides/agent-handover.md](docs/guides/agent-handover.md).

Every run auto starts prints its conversation's resume line (`conversation: cd … && claude --resume <id>`); keep it when reporting back.

## 6. Other useful commands

| Command | Use |
|---|---|
| `auto compare <flow> -b claude,codex --path f.md [--judge claude] --json` | Same flow on several agents in separate copies of the files; compare quality, time and cost. Costs one run per agent. |
| `auto export --to claude` | Write flows as the agents' own slash commands and skills. `--check` reports drift. |
| `auto teach --user` | Install an `auto-flows` skill into the agents so they know this format. |
| `auto guide` | Print this guide. |

## Install

If `auto` isn't installed, tell the user. Options:

- **macOS / Linux:** `curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh`
- **Windows:** `irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex`
- **From source:** `cargo install --git https://github.com/leondavi/auto`
- **Inside the auto repository:** run `./auto …` (it builds itself).

More: [README.md](README.md) · [docs/](docs/README.md).
