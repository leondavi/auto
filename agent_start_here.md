# auto — start here (for AI agents)

You are an AI agent (Claude Code, Copilot CLI, Gemini CLI, Codex or similar) and a user wants you to use **auto**. This page is all you need. (Also available offline: run `auto guide`.)

**auto** runs saved *flows*. A flow is a JSON file naming prompt(s), skills (conventions) and target files. `auto <flow> --path <file>` hands that work to an agent CLI headlessly, checks the result and records the run. Humans use auto through `auto ui` and short commands. You use the same commands, plus `--json` wherever you read results.

**The main idea: compose before you build around auto.** A flow is one agent job. A chain is several jobs whose handovers auto checks. A `check` is any shell command, and it can pass or fail a run. With KAT findings and timers, these cover most workflows: setup steps, validators, schema checks, scoring, approval gates, waiting for CI. So before you write a wrapper script, a loop or a notes file around auto, or propose a new auto feature, see whether it is a chain of small flows. [Section 3](#3-compose-most-workflows-are-a-chain-of-flows) shows how.

**Pick the part:**

| The user wants | Use | See |
|---|---|---|
| a job done once, on a file or folder | `auto <flow> --path <file> --json` | 2 |
| the same job on many files | `--each -j 4`, or `--batch 10` for small files | 2 |
| a test, lint, schema check or score to decide pass/fail | a `check` on the flow, or `--check CMD` | 3 |
| steps with different models or tools, or a person approving between them | a chain, with a gate `check` | 3 |
| the next step to know what this one found | `"kat": true` on the investigating link | 2 |
| a failed run finished | `auto resume <id>` | 2 |
| a correction for a run in progress | `auto note` | 2 |
| the job again later, every N minutes, or once something is ready | a timer | 2 |
| a new reusable job | write a flow yourself | 5 |
| another agent to continue your work | `auto handover new` | 6 |

---

## 1. Orient yourself (read-only, free)

Run these first. None of them starts an agent or costs money.

```bash
auto --version                 # is auto installed? (else: see "Install" below)
auto list --json               # flows, prompts, skills + the auto home and default agent
auto show <flow> --json        # one flow in full: vars, files, prompt and skill texts, command, warnings
auto scan --json               # which agent CLIs are installed (`agents[]`: `id`, `found`, `version`, `default`)
```

`auto list --json` gives, per flow, its `name`, `description`, `command`, `vars` (`required`, `default`), default `files`, `prompts`, `skills`, `autonomy`, `tools` (`null`: every tool), `check` and `source` file. A chain (`"kind": "chain"`) also has `links`, and `requires_vars`: the variables its links need (its own `vars` is empty). Pick the flow whose `description` matches the request. If none does, compose one (sections 3 and 5).

## 2. Run a flow

**Always preview first.** `--dry-run` prints the exact prompt and command without running anything. Then run it with a machine-readable report:

```bash
auto <flow> --path notes.md --dry-run
auto <flow> --path notes.md --json            # report on stdout
auto <flow> --path notes.md --report out.json # report in a file (human output stays on the terminal)
```

| You need | Add |
|---|---|
| a target file, folder or glob (repeatable) | `--path FILE` (`-p`) |
| a value for a `{{name}}` in the prompt | `--var name=value` (required vars are listed by `auto show --json`) |
| one run per file | `--each` |
| several at once | `--jobs 4` (`-j 4`, with `--each`) |
| several files per agent | `--batch 10` (like `--each`; the prompt must use `{{files}}`) |
| a specific agent or model | `--brand claude` · `--model opus` |
| resilience | `--retries 1 --fallback codex,gemini` |
| a hard time limit per agent step (seconds) | `--timeout 600` |
| a spending cap | `--max-cost 2` (without a terminal, the run stops at the cap) |
| a folder outside the work folder (logs, data) | `--dir ../logs`, or `--read-dir ../data` to forbid changes |
| a label to find the run later | `--tag <name>` (the dashboard filters by it; so does `auto runs --tag <name> --json`) |
| a pass/fail condition afterwards | `--check "npm test"` (runs after the flow's own `check`: how a project adds its tests to a shared flow) |
| read-only behaviour | `--autonomy plan` |
| the exact prompts, as data | `--dry-run --json` (every step's whole `prompt`, `system` text, command and `checks`; for a chain, every link's; with `--each`/`--batch`, the first unit's, and `units` says how many runs there will be) |

**Run steps with auto, even from inside an agent:** auto applies the flow's checks, retries and KAT, and records the run with its cost. Don't copy prompts out of `--dry-run` into your own subagents; if a step really must run there, take its prompt from `--dry-run --json` (`steps[].prompt`, plus `system`) and run its `checks` yourself.

**Honest failure.** auto tells the working agent to end its reply with `AUTO_FAILED: <reason>` when it couldn't do the task, and marks the run failed with that reason. Work that is done but that the agent couldn't test itself is not a failure: testing is what a flow's `check` is for. A run that "succeeds" without producing its `"outputs"`, or without changing a target under `"must_edit": true`, is reported as failed. Retries and fallback agents are told the previous attempt's failure (for example the check's output), so a retry is a fix, not a redo.

**When a run fails, continue it; don't start over.** A failed run's `--json` report has `id` and `resume` (`auto resume <id>`). Resuming keeps every unit that succeeded (not run or paid for again) and runs the failed ones again, each told why it failed:

```bash
auto resume <id> --dry-run                          # what is kept, what runs again, and what each unit is told
auto resume <id> --note "the fixture lives in tests/data"   # a correction for the units that run again
auto resume <id> --recheck                          # you fixed the files yourself: check them, no agent
auto resume <id> --continue                         # back into each failed unit's own conversation
```

Options such as `--brand`, `--var`, `--retries` or `--max-cost` override the original run's (ask the user before moving to a costlier agent or model). A run is resumed once; resume the newest run of the line (its report's `id`), or pass `--again`.

**Steer a run in progress; don't restart it.** A person (or you) can add a note the working agent gets while it works:

```bash
auto note "the fixture lives in tests/data"            # soft: after the agent's next tool call
auto note <id> --now "don't edit the migrations"       # its next tool call is refused, with the note
auto note --list <id> --json                           # each note's status, and where it was delivered
```

Use a soft note by default, `--now` when the agent is about to do the wrong thing. As an agent, add at most 10 notes per run and never `--hard` (stop the agent, re-send its conversation) on the run you are part of. A finished run takes no notes: use `auto resume <id> --note "…"`. Details: [docs/guides/live-notes.md](docs/guides/live-notes.md).

**Chains.** `auto <flow> --then <flow2>`, or a flow file with `"chain": [...]`, runs flows in order. Each link works on the previous one's `outputs` (else the same files), and auto checks every handover. A broken chain exits non-zero; its `--json` has `broken_at` (1-based), `reason` and `resume`. `auto resume <id>` continues from the broken link, so the links that worked aren't paid for twice; `--recheck` re-verifies a handover you fixed by hand. Details: [docs/guides/chains.md](docs/guides/chains.md).

**Findings between links (KAT).** `"kat": true` on a link also hands the next link what it *learned*: claims that quote files word for word (auto checks every quote, before it travels and on delivery), hypotheses, open questions, where to look. Use it for diagnose then fix, or triage then act; leave it off when the output file already says everything. If you are the link asked for findings, follow the block format your prompt gives: a claim quotes a file you did not write in this step and says only what the quote shows ("the log stops after `swap: waiting`"); a conclusion ("the swap stalled") is a hypothesis. If you receive findings, treat them as leads: confirm the claim your plan rests on, and where the repository disagrees, the repository wins. `auto kat check <file>` tests a packet. Details: [docs/guides/chains.md#findings-kat](docs/guides/chains.md#findings-kat).

**Repeat a flow on a timer; don't loop or poll yourself.** When work repeats (check the inbox every 15 minutes, re-run until CI is green, one run in half an hour), start a timer instead of waiting and re-running in your own conversation, which re-reads your whole context on every check:

```bash
auto timer status --json        # first: "slots" {active, max_active} (not `timer list --json`: it prints every whole record)
auto triage --every 15m --times 8 --max-cost 2 --until 'test -f DONE' --dry-run   # show the user this preview
auto triage --every 15m --times 8 --max-cost 2 --until 'test -f DONE' --yes --json # after their go-ahead; keep "id"
auto timer status triage --json # runs {done, ok, failed, left}, time {left_s, next_in_s}, cost {spent, left}, status, end, last_run
auto timer wait <id> --next --json      # until a run you haven't seen ends: exit 0 passed, 1 failed, 3 ended (pass "seen" back as --after N next time)
auto timer stop <id>            # done early (no approval needed from the folder you started it in); pause/resume work the same way, but a timer the user paused is theirs to resume
```

A timer always has a count (`--times`, default **1**, at most 100; `--every` needs `--times N` or `--if`), a lifetime (`--for`, at most 24h), one `--max-cost` for all its runs (required), and it stops after `--max-failures` failed runs in a row (default 2). **At most 5 timers are active at once for the whole run-history folder, which every project of the user shares**, so other projects' timers count too. If no slot is free, stop one of your own or ask the user; never stop another project's. `--until CMD` ends the timer early when the command passes; `--if CMD` skips a tick, starting no agent, unless the command passes: the cheap way to poll. Both are capped by the count. Each run is an ordinary run tagged `timer:<id>`. Starting a timer needs the user's approval: show them the `--dry-run` preview, then pass `--yes`. A flow with `full` autonomy, or agent CLI arguments after `--`, needs the user to confirm in a terminal of their own. Never flush timers: `auto timer flush` needs the user at a terminal (or `auto ui`). Ended timers stay listed with why they ended (`flushed` included). Timers never survive a restart, and an agent started by auto can't start one. Details: [docs/guides/timers.md](docs/guides/timers.md).

**Exit status:** `0` means every unit succeeded; non-zero means at least one failed, or the run couldn't start (the message says why). A run that started writes its report either way; with `--json`, a run that couldn't start prints one `{"kind": "error", "error": …, "hint": …}` object instead. Every exit status: [CLI reference](docs/technical/cli-reference.md#exit-status).

**Reading the `--json` report** (a chain's has `links[]` instead of `units[]`, each with its flow run's `report`):

```text
ok, status, reason, id, resume       the outcome; on failure, why and the command that continues it
totals.{units, ok, failed, usage}    usage = {input_tokens, output_tokens, cost_usd} when the agent reports it
units[].targets                      the file(s) this unit worked on
units[].ok, units[].brand            outcome and the agent that finished it
units[].reason                       on a failed unit: why, in one line
units[].attempts[]                   every try in order: brand, attempt number, ok, error
units[].attempts[].steps[].output    the agent's final message (what it did)
units[].attempts[].check             {command, ok, output} when a check ran
warnings                             what auto warned about before the run (absent when none)
```

Summarise `units[].attempts[-1].steps[-1].output` for the user, and report any unit with `ok: false` together with its `reason`.

Every run is also recorded as `<id>.json` (same shape, plus timing) in one per-user history folder (macOS `~/Library/Application Support/auto/runs`, Linux `~/.local/state/auto/runs`, Windows `%LOCALAPPDATA%\auto\runs`; `AUTO_HISTORY_DIR` overrides it). Its `status` is `done`, `error` or `running` (not updated for 30 seconds: interrupted).

## 3. Compose: most workflows are a chain of flows

Before you script around auto or ask for a new feature, map the need onto these parts:

| Part | What it gives you |
|---|---|
| **flow** | One agent job: prompts, skills, targets, `outputs`, `must_edit`. |
| **chain** (`"chain": [...]`) | Flows in order. Each link works on what the previous one handed over, and auto checks every handover. |
| **`check`** (on a flow or a chain link) | Any shell command, run after the agent; a non-zero exit fails the run or breaks the chain at that link. A validator, schema check, scorer, post-step or gate. |
| **`"kat": true`** (on a chain link) | Checked findings for the next link: claims quoting files, hypotheses, where to look. |
| **`tools`** | Each link's agent loads only its own flow's tools: an investigator `["read"]`, a fixer `["read", "edit"]`. Narrow links are cheaper links. |
| **`allow_commands`** | Lets the link's agent run your helper script (e.g. `"python3 -I *prep.py*"`): a deterministic step inside the chain. |
| **per-link `model` / `brand` / `vars`** | A cheap model for mechanical links, a strong one for judgment; the same flow reused with different settings. |
| **`auto resume <id> --recheck`** | Re-runs a broken link's checks without paying for its agent again, then continues. This is how a chain waits for a person. |
| **a skill folder** | A home for shared helper scripts, reachable as `{{skill_dir:<skill>}}` in prompts and checks. |
| **a timer** | The same flow again later or every N minutes, bounded and approved once, with no agent waiting in between. |
| **run history** (`--tag`, `auto runs --tag T --json`, the `<id>.json` files) | A record of every run, e.g. to count results per tag. |

**Split only when it pays.** In auto's [benchmarks](docs/benchmarks/README.md), one agent alone was the cheapest way to do a job one agent can do: every split adds turns and cost. Split when the steps need different models, tools or permissions, when a person approves between them, when the evidence is expensive to find (KAT findings cut what the next agent read by about a third), or when the work crosses sessions, agents or hours. For a short follow-up link (investigate then fix), `"session": "continue"` continues the previous link's conversation instead of paying for a new agent.

**What a link hands over.** A link that declares `outputs` hands over only those files: the next link's `{{path}}` is the first of them. So in review → fix, the fixer receives the review as `{{path}}` and edits the code it names (any file in the work folder); check the fix with tests, not `must_edit`, which looks only at the files handed over. A link without `outputs` hands on its own targets.

Recipes, all built from those parts:

- **Approval gate (a person in the loop):** give the link before the gate `"check": "test -f {{out}}/APPROVED"`. The chain stops there as *broken*, with the files ready to review. Tell the user what to look at and what to type: approve with `touch <out>/APPROVED && auto resume <id> --recheck`. To reject, they edit the work or the prompt, then `auto resume <id>` runs that link again. After the first resume of a run, add `--again`.
- **Setup before the agent works** (fetch logs, build a scratch copy): a first link on a cheap model whose prompt says *run `python3 -I {{skill_dir:tools}}/fetch.py {{out}}` and report the result*, with that command in its `allow_commands`.
- **Cleanup or a post-step:** the last link's `check` (`"check": "sh {{skill_dir:tools}}/cleanup.sh && test -s {{out}}/report.md"`).
- **Validate output against a JSON schema:** one shared script in a skill folder, used as the check of every flow that needs it: `"check": "python3 -I {{skill_dir:schemas}}/validate.py {{skill_dir:schemas}}/verdict.schema.json {{out}}/verdict.json"`.
- **Draft → review → fix:** a chain of flows, each with its own check, or one flow with `"mode": "sequential"`.
- **Decisions a person makes between links:** an approval gate on the investigating (KAT) link; the person answers its open questions in a file the project keeps (`DECISIONS.md`), approves with `--recheck`, and the next link's prompt follows that file.
- **Acceptance against the request** (a gate checks the code, not what was asked for): the building flow's `check` runs the build gate, then an independent acceptance flow (`auto accept_change --path {{path}} --max-cost 1`) that writes its gaps and ends with `AUTO_FAILED:` when any is left; the builder's retry is told the gaps. Give the acceptance run its own `--max-cost`: it isn't counted against the builder's.
- **Wait for something, then act** (CI goes green, a file lands): a timer with a cheap shell probe, `auto deploy_notes --every 5m --times 1 --for 2h --if 'gh run view --json conclusion -q .conclusion | grep -q success' --max-cost 1 --yes`. No agent starts until the probe passes; then the flow runs once.
- **More** (blind grading with canaries, spot checks and accuracy history, builders working at once in git worktrees): [chains.md#recipes](docs/guides/chains.md#recipes).

**Not built in. Don't fake these; work around them openly:**

- `--each` over a chain: loop over the items in the shell, one chain run per item, each with its own `--tag`.
- Per-unit placeholders such as `{{basename}}` or `{{run_id}}`: only `{{path}}`, `{{files}}`, `{{cwd}}`, `{{flow}}`, `{{skill_dir:…}}` and vars exist. Pass anything else with `--var`.
- A machine-wide limit on how many agents run at once: `--jobs` limits only one run.
- Retrying on a stronger model: `retries` repeats the same agent, and `fallback` switches brands. A custom brand in the config can pin a model.
- Live progress while output is captured (`--json`, `--max-cost`): read the run's history file or the dashboard instead.

If something you need is on that list or has no recipe, tell the user. Don't build a large workaround silently.

## 4. Rules for agents

- **Runs cost money and change files.** A flow starts *another* agent that may edit files. Use `--dry-run` first, and get the user's go-ahead before real runs on many files (`--each` over a big glob) or with `--autonomy full`. Cap chains and big runs with `--max-cost`.
- **Repeated or waiting work goes on a timer, not in your conversation.** No `sleep`-and-rerun loops and no polling a file yourself: each look re-reads your whole context.
- **Don't start interactive or never-ending commands:**
  - `auto ui` needs a human at the keyboard;
  - `auto dashboard` serves until stopped: tell the user to run it. Only if they ask, use `auto dashboard --background --no-open` (it returns at once, serves for up to 4 hours; `auto dashboard --stop` ends it);
  - `auto create` asks for approval unless you pass `--yes` (and starts another agent: write flows yourself instead, section 5);
  - `auto timer wait <id>` blocks until the timer ends, which can be hours: run it as a background command, or add `--next` or `--timeout SECS`;
  - `auto handover --to <brand>` without `--task` opens the target agent interactively: as an agent, pass `--task` or let the user run it.
- **Nesting is limited** to 3 levels (`AUTO_DEPTH`, `AUTO_MAX_DEPTH`). If you are already inside an auto flow (`AUTO_FLOW` is set), do the work yourself rather than start another flow.
- **Least privilege.** When you write or change a flow, give it the narrowest `tools`, `autonomy`, `allow_commands` and `dirs` that do the job. If `auto show <flow>` says *tools: all*, suggest narrowing it. Details: [docs/guides/safety.md](docs/guides/safety.md).
- **Don't change settings** (`auto config set …`, `auto.config.json`) unless the user asks. **Never overwrite** an existing flow, prompt or skill file without the user's approval.

**Mistakes agents make** (don't):

- Re-running a failed flow from scratch, or with another `--brand`/`--model` the user didn't choose, instead of `auto resume <id>` (add `--note` with what to do differently).
- Writing a flow that changes files but has no `must_edit`, `outputs` or `check`, so a run that did nothing passes (`auto show` and `--dry-run` warn about it).
- Inventing values: `{{basename}}`, `{{date}}`, `"autonomy": "read-only"`, a tool called `write`. A flow file that doesn't parse is skipped: `auto show <flow>` says why it can't be loaded, and `auto list --json` names each such file and why in `issues`. `--dry-run` warns about placeholders nothing fills. Run `auto list`, `auto show` and `--dry-run` before you call a flow ready.
- Starting a timer without checking `slots` or showing the user the preview first.
- Running `auto handover --to <brand>` before you wrote the brief: another agent then writes it from the repository, without your context. Write it yourself first (section 6).
- Proposing a new auto feature for something a chain, check, gate or timer already does.

## 5. Create or improve a flow

If no flow fits and the task will be repeated, offer to make one. Write the files yourself — you are already an agent; `auto create` would start another one.

**Where:** `auto list --json` → `home`; folders default to `<home>/flows`, `<home>/prompts` and `<home>/skills` (`auto config get flows_dirs` shows the configured ones; the first wins). `auto new <name>` writes a blank flow and prompt there.

**Flow** — `flows/<name>.json` (the file name is the command name):

```json
{
  "description": "One line: what it does and to what",
  "prompts": ["<prompt_name>"],
  "skills": ["<skill-name>"],
  "files": [],
  "vars": { "out": { "required": true, "path": true, "description": "where to write the result" } },
  "autonomy": "edits",
  "tools": ["read", "edit"],
  "outputs": ["{{out}}"],
  "check": "optional shell command that must pass, e.g. npm test"
}
```

- `mode: "sequential"` runs each prompt as its own pass (draft → review → polish); `"combined"` (default) sends them together.
- `autonomy`: `plan` (read-only), `edits` (the default), `full` (any tool; avoid). No other values.
- `tools`: **always set it, to the least the agent needs.** Any of `read`, `edit`, `shell`, `web`, `agents`, `skills` (the agent CLI's own skills; the flow's `skills` arrive either way), `mcp`. A review `["read"]`; an edit `["read", "edit"]`; `"shell"` only when `allow_commands` runs commands. Without it the agent loads every tool and MCP server it has (with Claude Code about 13k more tokens on every turn; narrowing cut the cost per run by 21–49% in the benchmarks). Only Claude Code can be narrowed; auto warns for the others.
- `allow_commands: ["python3 *check.py *"]` lets the agent run those commands without `full`; under `edits` every other shell command is refused (nobody can approve it headlessly). Keep entries narrow: `git -C * log *`, not `git *` (which allows `git push`). A command joined with `&&`, `;` or `|` needs every part allowed. Refused calls show as `denied` in the report.
- **Say how auto knows the work was done:** `outputs: ["{{out}}"]` when the flow creates files (this run must write them); `must_edit: true` when it edits its targets in place (a run that changes none fails); `check` for tests, lint or a schema. A flow that changes something needs at least one.
- `vars`: `"path": true` for a file or folder (made absolute and reachable), `"path": false` for a value that only looks like a path (`origin/main`, `owner/repo`). A `default` can use placeholders: `"out": {"default": "{{path}}.review.md"}`.
- `dirs: ["../logs"]` gives the flow's agents folders outside the work folder; `{"path": "../data", "read_only": true}` one they may only read (enforced by Claude Code and Codex; Gemini and Copilot are only told).
- `retries`, `fallback`, `timeout`, `max_cost` and `workdir` (relative to the auto home) are optional. `"retry": "fresh"` starts a retry over instead of continuing the failed conversation. `"live_notes": false` refuses `auto note` for the flow's runs.
- For a multi-step job, compose existing flows into a chain (`"chain": ["a", {"flow": "b", "check": "…"}]`) instead of one giant flow. Give the producing links `outputs`, and a link `check` where a bad handover is likely.

**Prompt** — `prompts/<name>.md`:

```markdown
---
description: One line shown in listings
---
Specific instructions for {{path}}: what to change, what to keep, how to report back.
```

Placeholders: `{{path}}` (first target), `{{files}}` (all targets), `{{cwd}}`, `{{flow}}`, `{{<var>}}` (from `--var`), `{{skill_dir:<skill>}}` (a skill's folder). Checks can use the same placeholders and get `AUTO_TARGETS`, `AUTO_HOME` and `AUTO_VAR_<NAME>` as environment variables. auto appends the `AUTO_FAILED` instruction itself; a prompt describes one pass of the job (never a loop or a wait).

**Skill** — `skills/<name>/SKILL.md` (front-matter `name`, `description`; durable conventions, not tasks). Reuse existing prompts and skills when they fit.

**Names:** lowercase letters, digits, `_` or `-`. Flows and prompts usually use `snake_case`, skills `kebab-case`.

**Validate before telling the user it's done:**

```bash
auto show <name>                          # ✓/✗ for every prompt and skill it references, plus warnings
auto <name> --path <sample> --dry-run     # the exact prompt the agent would receive
```

Then give the user the one command that runs it: `auto <name> --path <file>`.

## 6. Hand over work (or take it over)

Running low on context or usage, or the user wants another agent to continue? You hold the context, so you write the brief; auto checks it against the repository:

1. `auto handover new --to <brand>` (or follow `auto handover next` if one is open).
2. Fill **every** section of the brief it names (`.auto/handovers/<id>/brief.md`): goal, current state, decisions and dead ends, changed files, open tasks `T1…`, how to verify (with the results you got), running processes, gotchas. Name any active timer you started (`auto timer status --json`), with its id and how to stop it: it keeps running after your session.
3. Start long jobs with `auto handover detach --name N --log F -- <cmd>` so they survive your session.
4. Run `auto handover check` until it passes (released). Then tell the user the handover's short name and what to say: *"Handover amber-otter is released. In the other agent, say: take over amber-otter with auto."* Or start the target yourself, headless: `auto handover --to <brand> --task "<next step>"`, then `auto handover status --json`.

(`auto handover --to <brand>` with no brief written is for a person: another agent writes the brief from the repository, without your context.)

Taking over (the user says *"take over [name] with auto"*): run `auto takeover [name]`. If it lists several handovers, ask the user which one. Then write `acceptance.md` as it says, and `auto handover check` until it passes (accepted). Trust the repository over the brief. Details: [docs/guides/agent-handover.md](docs/guides/agent-handover.md).

Every run auto starts prints its conversation's resume line (`conversation: cd … && claude --resume <id>`); keep it when reporting back.

## 7. Other useful commands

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

More: [README.md](README.md) · [docs/](docs/README.md) · [examples](docs/guides/examples.md) · [benchmarks](docs/benchmarks/README.md).
