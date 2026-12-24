# Agent handover

Hand work from one agent session to another — same brand or across brands (Claude → Codex → Gemini → Copilot), or to and from a person — without losing the thread, and without trusting anyone's word for it. auto runs the handover as a short protocol and **checks every step against the repository and the running processes**.

```bash
auto handover --to codex          # hand the work in this repo to Codex
```

## The easy way: ask, then say the name

In the agent doing the work, just ask:

> please use auto to hand this work over

It writes and checks the brief, then tells you its short name:

> Handover **amber-otter** is released. In the other agent, say: *take over amber-otter with auto*.

In the other agent (any brand), say exactly that — or just *"take over with auto"*. It runs `auto takeover`, which:

- **takes it over right away** when one handover is waiting in this repository;
- **lists them** (name, title, from whom) when several are waiting, so the agent asks you which;
- says so when none is waiting here, and shows handovers waiting in other folders (with the `cd` to get there).

Every handover has such a name (two words, unique in the repository); it works anywhere an id does (`--id amber-otter`).

## What gets handed over (and what doesn't)

auto does **not** copy the conversation. Transcripts are long, partly stale, and stored in each agent's own format. Instead, the agent that has the context writes a **brief**, auto **checks** it, and the new agent **accepts** it:

| Crosses over | How |
|---|---|
| Goal, current state, decisions **and dead ends**, open tasks (`T1`, `T2`, …), gotchas | The brief, written by the source agent from its own memory |
| What changed | *Changed files*, checked against `git status` / `git diff` — every change must be listed or committed |
| How to check it works | *How to verify*: commands with the result the source got (auto can re-run allow-listed ones) |
| Responsibility for running jobs | *Running processes*: pid, log, status, stop, when it's done, what to do then — auto checks each is alive and won't die with the source |
| The way back | The source's resume line (e.g. `cd ~/proj && claude --resume <id>`), recorded automatically |

The repository itself is the rest of the context; the new agent is told to trust the repository where it disagrees with the brief.

## How it works

```
draft ──release (source)──▶ released ──accept (target)──▶ accepted
                                │  ▲  questions → answers / assumptions
                                └──┘
```

Everything lives in `.auto/handovers/<id>/` in your repo — ignored by git automatically. Each file has one writer: `brief.md` (source), `acceptance.md` (target), `answers.md` (source), `state.json` (auto).

**Release** — the source fills the brief, then `auto handover check` must pass:

| Step | Checked |
|---|---|
| R1 Brief | every section filled; open tasks numbered `T1`, `T2`, … |
| R2 Work saved | every changed or untracked file is listed (or committed): by its path, a folder holding it (`src/parser/`), or a name only that one changed file ends with (`parser.rs`; not `mod.rs` when two changed) |
| R3 Verified | each *How to verify* command has a recorded result that matches (`--run` re-runs allow-listed ones). A source that isn't allowed to run one writes `result: not run (why)` — a warning, and the target runs it |
| R4 Processes safe | each running job is alive, runs the stated command, its log is moving, and it is **not tied to the source's session** |
| R5 No secrets | no keys or tokens in the brief |

**Accept** — the target writes its acceptance, then `auto handover check` must pass:

| Step | Checked |
|---|---|
| A1 Read | it restates the goal, state and first step, and quotes the brief version it read |
| A2 Re-verified | it re-ran *How to verify* |
| A3 Processes adopted | it checked and took ownership of each running job |
| A4 Questions | every question is answered by the source, settled with a stated assumption, or waived by you |
| A5 Tasks | it acknowledges every open task |

`auto handover next` always prints exactly what's left to do — for whoever runs it, agent or person.

## Examples

### 1. Hand over to another agent — one command

```bash
auto handover --to codex
```

auto starts a handover, has a writer fill the brief from the repository, checks and releases it, then opens Codex with a short instruction to take over. When you exit Codex, auto checks its acceptance and prints both ways back:

```
◆ handover 20261201-200346-… · claude → codex
◆ release · codex writes the brief from the repository
✓ handover 1 of 1 ok · 30.5s
◆ accept · opening codex — it reads the brief and accepts it
✓ handed over to codex · add the config parser
  source: cd ~/proj && claude --resume f7b53d33-…
  target: cd ~/proj && codex resume 0193a2c1-…
```

Headless (CI, scripts, or another agent driving it): add a task.

```bash
auto handover --to gemini --task "Finish T1, then run the tests."
```

### 2. Two agents are already open

In the **source** agent (say Claude), type `/handover` — or just say *"run `auto handover next` and follow it"*. It writes the brief and runs `auto handover check` until the handover is released.

In the **target** agent (say Codex), type `/takeover amber-otter` (Codex: `/prompts:takeover`; the name is optional when only one is waiting) — or say *"take over amber-otter with auto"*. It reads the brief, re-verifies, adopts running jobs, writes its acceptance and runs the check until it is accepted.

Install the slash commands once: `auto export handover takeover --to claude` (and `--to codex --user`, `--to gemini`). Copilot CLI has no custom commands — just tell it to run `auto handover next`.

### 3. You have Claude's session id (and the commit you started from)

```bash
auto handover --source claude:f7b53d33-e5b4-49ed-8621-d4e349c909bb --since a1b2c3d --to codex
```

auto resumes that Claude conversation **as a fork** (`claude --resume <id> --fork-session`) — the original is never touched — and the fork writes the brief, covering the work since `a1b2c3d`. Then Codex takes over. The handover skill reaches the fork with its task, at the top of the prompt: a resumed Claude conversation keeps the system prompt it started with, so a skill added there would not arrive.

Lost the id? `--source claude:last` forks the most recent Claude conversation in this folder. If Claude can't be resumed (out of usage, or the conversation expired), the target writes the brief from the repository instead and marks what it can't know.

### 4. Fresh context, same agent

Your Claude conversation is full? `auto handover --to claude` hands the work to a new Claude session with a clean, checked brief. The old conversation's resume line stays in the handover.

### 5. Hand over a running job

Start long jobs detached, so they survive your session and can be handed over:

```bash
auto handover detach --name train --log runs/train.log -- python train.py --cfg v3.yaml
```

It prints the block for the brief's *Running processes* section. The release checks each job is alive and isn't tied to the source agent's session (a job started from an agent's own shell may stop when that session ends — the check says so and how to fix it). The target checks it again and takes ownership.

`auto handover check` on its own is also a quick *"is everything I left running still fine?"*.

### 6. A person hands over (or takes over)

```bash
auto handover new --to claude      # writes the brief template, with git facts pre-filled
$EDITOR .auto/handovers/*/brief.md
auto handover check                # until it passes (released)
auto handover --to claude          # Claude takes over
```

Taking over from an agent yourself works the same way: `auto handover next`, write `acceptance.md`, `auto handover check`.

### 7. An agent hands over by itself

Agents that use auto (see [agent_start_here.md](../../agent_start_here.md)) can hand over when they run low on context or usage: `auto handover new --to codex`, fill the brief, `auto handover check`, then tell you to run `auto handover --to codex` (or run it with `--task`).

## Commands

| Command | Does |
|---|---|
| `auto handover --to BRAND [--source BRAND:ID\|BRAND:last] [--since SHA] [--writer BRAND] [--task TEXT]` | Drive the whole handover; run it again to continue from where it stopped |
| `auto takeover [NAME]` | The receiving side: take over the only waiting handover (or the named one), or list them to choose |
| `auto handover new [--to BRAND] [--since SHA]` | Start one: writes the brief template |
| `auto handover next [--as source\|target]` | What to do next |
| `auto handover check [--stage released\|accepted] [--run --allow PATTERN] [--require-commit] [--waive]` | Validate and move the stage |
| `auto handover status [--all]` | Every step of a handover (or all of them here) |
| `auto handover detach --name N [--log F] -- CMD…` | Start a job detached, print its brief block |
| `auto handover cancel ID` | Cancel |

`new`, `check`, `status`, `next` and `takeover` take `--json`. With several open handovers in one repo, pick one with `--id NAME` (the short name or the id).

## Good to know

- **Nothing heavy.** auto reads no transcripts and scans no session stores; it checks files, git and processes, and records a small status file. It never edits a file an agent wrote.
- **Commands from the brief only run when you allow them** (`--run --allow 'cargo test*'` in your terminal, or `allow_commands` in your own `handover` / `takeover` flow). A pattern never covers a command that chains or redirects (`;`, `&&`, `|`, `$( )`, `>`): such a command runs only if allowed word for word. `--allow` and `--waive` are refused when an agent runs them — they are your decisions. (Any agent auto started counts as an agent here, whatever its CLI.)
- **Nesting.** `auto handover --to …` starts agents, so it keeps to the same limit as a run: started by an agent that auto itself started, and so on, more than `AUTO_MAX_DEPTH` (default 3) levels deep, it refuses before anything starts.
- **What the built-in commands pre-approve:** `auto handover next/new/check/status`, `auto takeover`, and read-only git (`status`, `diff`, `log`, `show`). Everything else — running tests, `auto handover detach`, commits — goes through the agent's normal permission prompts.
- **Gemini resume lines** use `gemini --resume <id>`; if your Gemini CLI only accepts `latest` or an index there, use `gemini --list-sessions` in the folder.
- **Customise it.** The built-in `handover` and `takeover` flows and the `handover-brief` skill are yours to override: put a flow or skill with the same name in your folders (e.g. your team's brief sections via `required_sections:` in the skill).
- **On the dashboard,** the Handovers tab shows every handover, each step's result, running jobs and who acts next.
- **Resume lines everywhere.** Every agent run auto starts now prints its conversation: `conversation: cd ~/proj && claude --resume <id>`.
