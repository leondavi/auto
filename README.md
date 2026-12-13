<p align="center">
  <img src="assets/logo-wordmark.svg" alt="auto — Set the route once. auto drives the distance." width="600">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.3.3"><img alt="Download" src="https://img.shields.io/github/v/release/leondavi/auto?color=debe80&label=download"></a>
  <img alt="Version 0.3.3" src="https://img.shields.io/badge/version-0.3.3-debe80">
  <a href="https://github.com/leondavi/auto/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/leondavi/auto/ci.yml?branch=main&label=tests&color=2b2b2b"></a>
  <img alt="macOS" src="https://img.shields.io/badge/macOS-supported-2b2b2b?logo=apple">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-supported-2b2b2b?logo=windows">
  <img alt="Linux" src="https://img.shields.io/badge/Linux-supported-2b2b2b?logo=linux">
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-2b2b2b">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.3.3"><b>Download v0.3.3</b></a> ·
  <a href="docs/guides/getting-started.md">Get started</a> ·
  <a href="#examples">Examples</a> ·
  <a href="docs/README.md">Docs</a> ·
  <a href="agent_start_here.md">For AI agents</a>
</p>

---

**auto turns the jobs you keep giving your AI agent into one-word commands.**

Tidy these notes. Review that change. Migrate those tests. You explain a job once, as a *flow*: what to do, your conventions, and which files. From then on, one short command runs it with **Claude Code, GitHub Copilot, Gemini, Codex** or any other agent CLI. It works on one file or a hundred, retries what fails, and tells you honestly what happened.

```bash
auto polish_docs --path README.md
```

| Without auto | With auto |
|---|---|
| Retype the instructions every time. | Write them once, as a flow. |
| Re-explain your conventions. | Conventions live in a skill that every flow can share. |
| Point at files one by one, and babysit each run. | `auto polish_docs --each --jobs 4` works through them all. |
| Hope it worked. | A clear pass or fail for every file, with the reason. |

**Contents:** [Quick start](#quick-start) · [How it works](#how-it-works) · [Examples](#examples) · [What else it does](#what-else-it-does) · [Safe by default](#safe-by-default) · [Install](#install) · [Reference](#reference) · [What's new](#whats-new-in-030)

## Quick start

**1. Install** (macOS and Linux; [Windows and installers below](#install)):

```bash
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh
```

You also need at least one agent CLI installed and signed in, such as Claude Code, Codex, Gemini CLI or Copilot CLI. auto uses your own sign-in; no API key goes through auto. Run `auto --scan` to see which agents auto can find.

**2. Pick a way in:**

| | |
|---|---|
| **Ask your agent** | Paste this into your agent:<br>*Read https://github.com/leondavi/auto/blob/main/agent_start_here.md (or run `auto guide`). Explain in a few lines what auto is and how it could help the way we work here. Then find the jobs I keep asking you for and turn them into auto flows.* |
| **Open the app** | Run `auto ui`. Pick a flow and press Enter: a short wizard asks what to work on (this folder, or files you choose), lets you adjust settings, and shows a review before **Run**. Three starter flows are ready to try, your agent can draft new ones in the **Create** tab, and `c` chains flows together. |
| **Use the command line** | Try a starter flow: `auto meeting_action_items --path notes.md --dry-run` shows exactly what would run, without running it. |

The first time, auto offers to create a folder for your flows (`~/.auto` on macOS and Linux; on Windows you choose). Nothing is created until you say yes.

## How it works

A **flow** is a small JSON file. It names a **prompt** (what to do) and, optionally, **skills** (your conventions). Prompts and skills are plain Markdown, and one skill can serve many flows.

```text
flows/meeting_action_items.json      the job: which prompt, which skills, which rules
prompts/extract_action_items.md      what to do
skills/action-item-checklist/        how you like it done
```

```json
{
  "description": "Turn meeting notes into a checklist of action items",
  "prompts": ["extract_action_items"],
  "skills": ["action-item-checklist"],
  "must_edit": true
}
```

The file name becomes the command: `flows/meeting_action_items.json` runs as `auto meeting_action_items`. Flows live in `~/.auto`, or inside a repository next to an `auto.config.json` (`{}` is enough), so the whole team shares them. You don't have to write them by hand, either: `auto create "turn meeting notes into a checklist with owners and due dates"` has your agent draft the flow, and you approve it.

Every flow run gets the same safety net:

- **Honest results.** `"must_edit": true` fails a run that changed nothing. `"outputs"` fails a run that didn't produce its files. An agent that can't finish says `AUTO_FAILED: <reason>`, and auto reports that reason.
- **Checks.** `"check"` is any shell command (tests, a linter, a schema check). If it fails, the run fails.
- **Retries that learn.** When an attempt fails, the next one is told why, including the failing check's output. A retry fixes the problem instead of starting over.

## Examples

Three real setups, from a two-minute first flow to jobs that would otherwise take an afternoon. Each one uses only the features described in [the flow format](docs/technical/flow-format.md) and [chains](docs/guides/chains.md).

### 1. Your first flow, in two minutes

**The job:** add missing docstrings to a Python file, a chore you would otherwise explain again every time.

```bash
auto new add_docstrings
```

This writes an empty flow and prompt into your auto folder. Fill in the prompt, `prompts/add_docstrings.md`:

```markdown
---
description: Add docstrings where they are missing
---
Add a short docstring to every public function and class in {{path}} that lacks one.
Say what it does and what it returns, in one or two sentences. Don't change any code.
```

Then tell the flow, `flows/add_docstrings.json`, that a successful run must change the file:

```json
{
  "description": "Add missing docstrings to a Python file",
  "prompts": ["add_docstrings"],
  "tools": ["read", "edit"],
  "must_edit": true
}
```

`tools` is the least the agent needs: it can read and edit files, and loads nothing else (no shell, web, subagents, or your MCP servers). That's safer, and with Claude Code each turn starts about 13k tokens lighter.

Preview it, then run it:

```bash
auto add_docstrings --path billing.py --dry-run   # prints the exact prompt and agent command
auto add_docstrings --path billing.py
```

```text
✓ add_docstrings 1 of 1 ok · 24.1s
```

That's a reusable command. Run it on a whole folder with `--path 'src/**/*.py' --each`, or with another agent with `--brand codex`.

### 2. Migrate a whole test suite, file by file, while you do something else

**The job:** move 60 test files from `unittest` to plain `pytest`. By hand, that's a day of careful, repetitive edits. One agent session on all 60 files at once runs out of context and stops checking its work. As a flow, every file gets its own fresh agent, is verified by its own tests, and is retried with the failure in hand.

`flows/unittest_to_pytest.json`:

```json
{
  "description": "Convert one unittest file to plain pytest, keeping every test",
  "prompts": ["unittest_to_pytest"],
  "skills": ["our-testing-style"],
  "files": ["tests/**/test_*.py"],
  "must_edit": true,
  "tools": ["read", "edit", "shell"],
  "allow_commands": ["python -m pytest *"],
  "check": "python -m pytest -q {{path}}",
  "retries": 1,
  "fallback": ["codex"],
  "timeout": 900
}
```

`prompts/unittest_to_pytest.md`:

```markdown
---
description: Convert a unittest file to pytest
---
Convert {{path}} from unittest to plain pytest: test functions instead of TestCase
classes, bare `assert` instead of `self.assert*`, fixtures instead of setUp/tearDown.
Keep every test and every assertion; never change what is being tested.
When you're done, run `python -m pytest -q {{path}}` and fix anything that fails.
```

Run it over every test file, four at a time, with a spending cap and a tag to find it later:

```bash
auto unittest_to_pytest --each --jobs 4 --max-cost 15 --tag pytest-migration
```

```text
  ✓ test_billing.py   claude · 41.3s
  ✓ test_invoices.py  codex · 77.9s
  ✗ test_legacy_io.py  agent reported failure: patches a module global that two other files rely on
  …

✗ unittest_to_pytest 59 of 60 ok · 1412.6s · 2100k / 96k tokens · $11.8200

  fix it, then continue (the 59 that worked are kept):
    auto resume 20261203-091207-2218840-5c1e
  add --note "…" to tell the agent what to do differently
  or, if you fixed the files by hand, check them without running the agent:
    auto resume 20261203-091207-2218840-5c1e --recheck
```

Decide how that global should be handled, then finish the last file without paying again for the other 59:

```bash
auto resume --note "move the global into a fixture in conftest.py; the other two files can use it"
```

The agent on `test_legacy_io.py` is told why it stopped last time and what you decided. The 59 finished files are kept as they are.

What auto did for you along the way:

- **Ran each file's own tests** (`check`). A conversion that breaks a test isn't reported as done.
- **Retried with the evidence.** When a check failed, the next attempt got pytest's output. After two tries, `codex` took over.
- **Refused silent no-ops.** `must_edit` fails a file the agent didn't actually change.
- **Stopped honestly.** The agent couldn't safely convert one file, so it said why instead of guessing, and auto told you how to continue.
- **Kept what worked.** `auto resume` runs only the file that failed, with its failure and your note. Fixed it yourself? `--recheck` runs its tests without an agent.
- **Stayed within budget.** `--max-cost 15` caps the whole run, and every run is searchable by its tag on the dashboard.

The same flow works for any file-by-file job: JavaScript to TypeScript, one logging library to another, adding type hints, translating docs.

### 3. From bug report to a tested fix, with your approval in the middle

**The job:** a bug report comes in. Someone reads the logs, finds the cause, writes a fix and a regression test, and then writes the pull request. A **chain** runs these as separate, checked steps. It **pauses for your approval** of the diagnosis before any code changes, and uses a cheaper model for the write-up.

`flows/fix_issue.json`, a chain of three small flows:

```json
{
  "description": "Diagnose a bug, fix it with a regression test, write the PR text",
  "chain": [
    { "flow": "diagnose", "check": "test -f {{out}}/APPROVED" },
    "implement_fix",
    { "flow": "write_pr", "brand": "claude", "model": "haiku" }
  ],
  "vars": {
    "issue": { "required": true, "description": "the bug report, in words" },
    "out": { "default": "fixes/latest", "path": true, "description": "folder for the diagnosis, notes and PR text" }
  },
  "dirs": [{ "path": "../logs", "read_only": true }],
  "max_cost": 5.00
}
```

The three links are ordinary flows that you can also run on their own:

| Link | Its flow says | What auto checks |
|---|---|---|
| `diagnose` | Read the code and the logs in `../logs`, find the cause of `{{issue}}`, and write the cause and a fix plan to `{{out}}/diagnosis.md`. Don't change code. | `"outputs": ["{{out}}/diagnosis.md"]` must exist and not be empty. Then the gate: `{{out}}/APPROVED` must exist. |
| `implement_fix` | Make the fix described in `{{path}}` (the approved diagnosis), add a regression test, run `python -m pytest -q`, and summarize the change in `{{out}}/changes.md`. | `"check": "python -m pytest -q"`: the whole suite must pass (`"allow_commands": ["python -m pytest *"]` lets the agent run it too). `"outputs": ["{{out}}/changes.md"]`. |
| `write_pr` | Turn `{{path}}` (the change summary) into a pull request title and description in `{{out}}/PR.md`. | `"outputs": ["{{out}}/PR.md"]`. |

Each link works on what the previous one produced: `implement_fix` gets the diagnosis, and `write_pr` gets the change summary. Every link can read `../logs`, and none can change it: the folder is read-only (Claude Code blocks file edits there, and Codex's sandbox keeps it read-only).

```bash
auto fix_issue --var issue='Refunds over $1,000 are rounded to the nearest dollar' --var out=fixes/issue-812
```

The chain stops at the gate, on purpose:

```text
✗ chain fix_issue broken at link 1/3 (diagnose) · 94.2s · $0.41
  handover check `test -f /home/you/shop/fixes/issue-812/APPROVED` failed
  not run: implement_fix, write_pr

  fix it, then continue from link 1:
    auto resume 20261203-101544-4521007-c9e2
  or, if you fixed the files by hand, check them without re-running the agent:
    auto resume 20261203-101544-4521007-c9e2 --recheck
```

Read `fixes/issue-812/diagnosis.md`. If you agree, approve it and let the chain continue:

```bash
touch fixes/issue-812/APPROVED && auto resume 20261203-101544-4521007-c9e2 --recheck
```

`--recheck` re-runs the gate without paying for the diagnosis again, then runs the fix and the write-up. If you don't agree, edit the diagnosis (or the `diagnose` prompt) and resume. If the fix later fails its tests and runs out of retries, the chain stops at that link and `auto resume` picks up there. The diagnosis you approved is kept.

Why this saves hours: nobody writes code against a wrong diagnosis, the test suite gates every fix, the routine write-up runs on a cheap model, and the whole thing is one command you can run again for the next bug. See [Chains](docs/guides/chains.md) for more patterns: validators, schema checks, scorers and blind grading.

## What else it does

**Any agent, no lock-in.** Switch per run (`--brand codex`), fall back automatically (`--fallback codex,gemini`), or compare agents on *your* task and let one judge the results:

```bash
auto compare review_rust -b claude,codex,gemini --judge claude
```

**Hand work to another agent.** Out of usage, context full, or want Codex to finish what Claude started? `auto handover --to codex`. The current agent writes a brief (goal, state, decisions, changed files, open tasks), auto checks it against the repository, and the new agent takes over. See [Agent handover](docs/guides/agent-handover.md).

**Findings that carry their evidence (KAT).** In a chain, the link that investigates can hand the next one its findings, each claim quoting a log or file. auto checks every quote is really there before the note travels, turns anything it can't back into a hypothesis, and looks again when the next link starts, so stale evidence is flagged instead of trusted. Turn it on with `"kat": true` on the investigating link. See [Findings (KAT)](docs/guides/chains.md#findings-kat) and [how it works](docs/architecture/kat.md).

**Every run, live in your browser.** `auto dashboard` shows what's running, what it costs, which chains are waiting for you, and what needs your attention.

<p align="center"><img src="assets/dashboard-overview.jpg" alt="The auto dashboard: running flows, activity, chains, tags and recent runs" width="820"></p>

**Works where you are:** a terminal app (`auto ui`), one-line commands, GitHub Actions and other CI, and slash commands inside your agent (`auto export --to claude`, then `/meeting_action_items notes.md`).

## Safe by default

- **Preview first.** `--dry-run` prints the exact prompt and agent command without running anything.
- **Only the folders it needs.** An agent can reach its work folder, the folders of the files you point it at, and the folders you list in `dirs`. Mark a folder read-only and the agent can read it but not edit it (enforced by Claude Code and Codex; auto warns when an agent can't, or when a command you allowed could still change it). Never the filesystem root, your home folder, or credential folders such as `~/.ssh` and `~/.aws`.
- **Limits you set.** `--max-cost` caps the spend, `--timeout` stops a stuck agent, and agents can't start agents endlessly.
- **Only the tools it needs.** `"tools": ["read", "edit"]` and the flow's agent loads just those: no shell, web, subagents, installed skills or MCP servers unless the flow lists them. With Claude Code that also takes about 13k tokens off every turn. auto warns when the list leaves out something the flow needs, and when an agent can't be narrowed.
- **Headless means no surprises.** Without a person to approve them, commands outside `allow_commands` are refused. The agent is told up front which commands it may run, and when it's refused one anyway, auto suggests the narrowest entry that would allow it (`git -C * log *`, never a bare `git *`).
- **A failure isn't the end of the road.** `auto resume` continues a failed run, keeping the work that succeeded and telling the agent what went wrong.
- **Nothing behind your back.** auto asks before creating its folder, and never changes your settings or flows unless you ask.

## Install

**One line:**

```bash
# macOS / Linux
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh
```

```powershell
# Windows
irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex
```

**Or download an installer** from [release v0.3.3](https://github.com/leondavi/auto/releases/tag/v0.3.3):

| Your computer | File |
|---|---|
| Mac, Apple Silicon | [auto_0.3.3_aarch64.dmg](https://github.com/leondavi/auto/releases/download/v0.3.3/auto_0.3.3_aarch64.dmg) |
| Mac, Intel | [auto_0.3.3_x64.dmg](https://github.com/leondavi/auto/releases/download/v0.3.3/auto_0.3.3_x64.dmg) |
| Windows | [auto_0.3.3_x64-setup.exe](https://github.com/leondavi/auto/releases/download/v0.3.3/auto_0.3.3_x64-setup.exe) |
| Debian / Ubuntu | [auto_0.3.3_amd64.deb](https://github.com/leondavi/auto/releases/download/v0.3.3/auto_0.3.3_amd64.deb) or [auto_0.3.3_arm64.deb](https://github.com/leondavi/auto/releases/download/v0.3.3/auto_0.3.3_arm64.deb) |
| Any Linux | [auto-x86_64-unknown-linux-gnu.tar.gz](https://github.com/leondavi/auto/releases/download/v0.3.3/auto-x86_64-unknown-linux-gnu.tar.gz) or [auto-aarch64-unknown-linux-gnu.tar.gz](https://github.com/leondavi/auto/releases/download/v0.3.3/auto-aarch64-unknown-linux-gnu.tar.gz) |

**Or build from source** (needs [Rust](https://rustup.rs)): `cargo install --git https://github.com/leondavi/auto`

Checksums for every file: [SHA256SUMS](https://github.com/leondavi/auto/releases/download/v0.3.3/SHA256SUMS). `auto --version` tells you which auto you have.

## Reference

| You want to… | Command | Guide |
|---|---|---|
| Browse, create, run and configure | `auto ui` | [Getting started](docs/guides/getting-started.md) |
| Let your agent write a flow | `auto create "…"`, or the **Create** tab | [Creating flows](docs/guides/creating-flows.md) |
| Write a flow by hand | `auto new <name>` | [Flow format](docs/technical/flow-format.md) |
| Teach your agents auto's format | `auto teach --user` | [Creating flows](docs/guides/creating-flows.md#inside-your-agents-own-session) |
| Run over many files, in parallel, with retries | `--each --jobs 4 --retries 1 --fallback codex` | [Automation and CI](docs/guides/automation-and-ci.md) |
| Run in GitHub Actions | `uses: leondavi/auto@v0.3.3` | [Automation and CI](docs/guides/automation-and-ci.md#github-actions) |
| Continue a failed run, keeping what worked | `auto resume`, `--note "…"`, `--recheck`, `--continue` | [Resuming a failed run](docs/guides/resuming.md) |
| Add a note to a run while it works | `auto note "…"`, `--now`, `--hard` | [Live notes](docs/guides/live-notes.md) |
| Chain flows, then resume if one breaks | `auto draft -p notes.md --then polish_docs`, or `c` in `auto ui`; `auto resume` | [Chains](docs/guides/chains.md) |
| Hand the next link checked findings | `"kat": true` on a chain link; `auto kat show` | [Findings (KAT)](docs/guides/chains.md#findings-kat) |
| Give the agent an extra folder | `--dir ../logs`, or `"dirs"` in the flow | [Flow format](docs/technical/flow-format.md) |
| Let it read a folder but never change it | `--read-dir ../data`, or `{"path": "../data", "read_only": true}` | [Read-only folders](docs/technical/flow-format.md) |
| Cap what a run may spend | `--max-cost 2.00` | [Cost limits](docs/guides/chains.md#cost-limits) |
| Find the best agent for a job | `auto compare <flow> -b claude,codex,gemini --judge claude` | [Comparing agents](docs/guides/comparing-agents.md) |
| Use flows inside your agent | `auto export --to claude`, then `/meeting_action_items notes.md` | [Flows inside your agents](docs/guides/flows-inside-agents.md) |
| Hand work to another agent | `auto handover --to codex`, or `/handover` then `/takeover` | [Agent handover](docs/guides/agent-handover.md) |
| Watch every run live | `auto dashboard`, or `w` in `auto ui` | [Dashboard](docs/guides/dashboard.md) |

Under the hood: [architecture](docs/architecture/overview.md) · [flow format](docs/technical/flow-format.md) · [CLI reference](docs/technical/cli-reference.md) · [configuration](docs/technical/configuration.md) · [reports](docs/technical/reports.md).

## For AI agents

Agents use auto too. They find flows (`auto list --json`), preview and run them, read the JSON reports, and compose new flows and chains. Point your agent at [agent_start_here.md](agent_start_here.md), or have it run `auto guide`.

## What's new in 0.3.3

Least privilege for flow agents ([#29](https://github.com/leondavi/auto/issues/29)), fewer refused commands, and faster runs on large repositories. Both benchmarks were rerun with it.

- **Least privilege: `tools`.** A flow can list the only tools its agent loads: `"tools": ["read", "edit"]`, from `read`, `edit`, `shell`, `web`, `agents`, `skills` (the agent CLI's own installed skills) and `mcp` (its MCP servers). Claude Code then gets `--tools`, `--strict-mcp-config` and `--disable-slash-commands`, so nothing else is loaded or described to the model. That is safer, and cheaper on every turn: in both benchmarks, rerun with narrowed flows, every agent started about 13k tokens lighter (22k → 9k), the fixing agent read about half as much, and costs fell by 21–49% in the main arms ([context](docs/benchmarks/context/README.md#rerun-with-least-privilege-tools-2026-12-13), [KAT](docs/benchmarks/kat/README.md#rerun-with-least-privilege-tools-2026-12-13)). Other agents have no such setting yet: they load everything, and auto warns. auto also warns when the list leaves out what the flow needs (`shell` for `allow_commands`, `edit` for `outputs` or `must_edit`).
- **Agents are told to use it.** The agent guide (`auto guide`), the drafting prompt behind `auto create`, and the skill `auto teach` installs tell agents to give every flow the narrowest `tools`, `autonomy`, `allow_commands` and `dirs`. `auto new` writes `"tools": ["read", "edit"]`, `auto show` says *tools: all* for a flow that doesn't set it, and the example flows set it. auto's own one-off questions (drafting a flow, judging a comparison) only read.
- **Fewer refused commands.** The headless prompt now names what Claude Code refuses (pipes, `$(…)`, variables, loops, redirects to `/tmp`) and tells the agent to read and search with its file tools. With `read` in `tools`, Claude Code also gets its `Grep` and `Glob` tools. In the context benchmark, refused tool calls fell from 163 to 48.
- **Large files don't slow a run down.** auto fingerprints a run's targets several times (for `must_edit` and chain handovers). Files over 8 MB are now compared by size and modification time instead of being read whole each time: on a 1.1 GB repository, a two-link chain spent 6.5 s doing this.
- **Fixed: a trimmed KAT packet pointed at a file the next agent couldn't open.** The whole packet's folder (that handover's only) is now given to the agent read-only, and the prompt tells it to read the file.

<details>
<summary><b>Earlier releases</b></summary>

### 0.3.2

Fixes from a field review of a long build with KAT, and from a new benchmark of Opus at its lowest effort.

- **Nothing a trim cuts is lost.** When a KAT packet is over its budget, auto now keeps the whole packet, checked the same way, beside the trimmed one. The next agent is told the `auto kat show` command that prints it, so a cut `shows` note or quote is a lookup away, not a second investigation. It travels through `auto resume` with the packet.
- **Clearer rules for the agent writing findings.** The KAT instructions now:
  - list the size caps (20 items per list, 5 quotes per claim) and the real trim order (the old text said "from the end");
  - separate what a file shows ("the log stops after `swap: waiting`") from a conclusion ("the swap stalled"), which belongs in a hypothesis with a test;
  - say that a quote from a review or earlier findings shows only what that document says.

  The next agent is told the same.
- **The exact prompts, as data: `--dry-run --json`.** A flow or chain run with `--dry-run --json` prints every step's whole prompt and skills text, the command auto would start, and the checks that must pass, as JSON. Before, `--dry-run` printed only a display you had to strip. `agent_start_here.md` now tells agents to run steps with auto rather than paste prompts into their own subagents, and to use this when a step really must run elsewhere.
- **Fixed: work that couldn't be tested was reported as failed.** auto's honest-failure instruction made agents end with `AUTO_FAILED` when a headless run refused their own test command, even after a correct fix. That was 4 of 72 runs in the benchmark below, and it broke two chains. Work that is done but untested is now reported in the reply, not as a failure: testing is what a flow's `check` is for.
- **Clearer: `must_edit` says what it checked.** "no target file was changed (checked: findings.md)". In a chain, a link gets the previous link's `outputs` as its targets, which the old message hid.
- **A new benchmark: [context](docs/benchmarks/context/README.md).** 78 runs with every agent on Opus at low effort and the smallest auto-compact window (100k): one agent alone, a Claude Code subagent, an auto chain with a findings file, and an auto chain with KAT.
  - No run came near the window: the peak was 36.8k tokens, with no compactions.
  - One agent alone was cheapest.
  - On the one long task, with three faults in one report, the KAT chain passed 5 of 6 runs; the prose chain passed 1 of 6. The prose findings named the missed fault every time, but as an aside.
- **Agent guide:**
  - `--check` is how a project adds its own tests to a shared flow or a skill's gate.
  - The acceptance recipe looks at screenshots under the conditions that matter (season, screen shape, frame rate).
  - A shared resource such as game windows is limited in the script that uses it.

### 0.3.1

Fixes and small changes from building a 40,000-line game with auto and KAT, and from two reviews of the code.

- **KAT findings wait at an approval gate.** A KAT link that breaks on its own `check` (a gate waiting for a person to answer its open questions) now keeps its findings. After `auto resume <id> --recheck`, the next link receives them. Before, they were lost. See [Waiting for a person](docs/guides/chains.md#waiting-for-a-person).
- **Open questions are never trimmed before claims.** Over its budget, a packet now drops hypotheses and claims (all but the first) before any open question, and names each question it drops. A dropped question is a decision the next agent makes without knowing it was open.
- **Fixed: evidence in read-only folders.** Quotes from a folder given with `--read-dir` (or `"read_only": true`) were always demoted to hypotheses as "outside the allowed folders". They are checked now.
- **Fixed: a project folder as the target.**
  - With `--path <project>`, a KAT link could cite a file it had just written; now each changed file in the folder counts as its own.
  - `must_edit` no longer counts a build or `git status` as an edit, and no longer misses edits in a large repository. In a git repository, files git ignores are left out; elsewhere, `.git`, `node_modules` and `target`.
  - Resuming a chain whose handed-over folder changed since the handover now stops and says so (pass `--as-is`), instead of quietly continuing on half-edited files.
- **Fixed: retries are judged on the whole unit.** A retry that keeps the previous attempt's edit and only fixes what the check complained about no longer fails with "no target file was changed". An output written by an earlier attempt still counts.
- **Fixed: KAT quotes and freshness.**
  - A quote copied across a blank line is found.
  - A repeated log line whose quoted copy changed is reported as changed, not "moved".
  - A cited file swapped for a link to another file is stale, not read.
  - An `absent` quote in a log that grew past 8 MB is stale, not "holds".
  - Many demoted claims no longer get a packet refused.
  - Packet text is cleaned of terminal escape codes before it is printed.
- **Fixed: allowed commands with environment settings.** `GAME_SMOKE=1 godot *` became `shell(GAME_SMOKE=1)` for Copilot and `run_shell_command(GAME_SMOKE=1)` for Gemini. Now it is `godot`.
- **Smaller fixes and changes:**
  - Skills can name their own folder: `{{skill_dir:<name>}}` is filled in inside skill text, as in prompts and checks.
  - `auto show --json` lists each chain link's `kat`.
  - A retry sees the last 2,000 characters of a failed check's output (was 600).
  - A fallback agent that isn't installed no longer hides why the unit failed.
- **New recipes** in [agent_start_here.md](agent_start_here.md), built from parts auto already has:
  - an independent acceptance check against the request;
  - decisions a person makes between links, kept in `DECISIONS.md`;
  - builders working at the same time, each in its own git worktree.

### 0.3.0

- **Findings that carry their evidence: KAT.** In a chain, the link that investigates can now hand the next link its findings, next to its files, so the next agent doesn't read the same logs again. Turn it on with `"kat": true` on that link.
  - Each claim quotes a file or log line word for word. auto finds every quote in its file before the findings travel, and works out the line numbers itself.
  - A claim auto can't back, or one that cites a file the same link wrote, becomes a hypothesis: kept, but never passed off as fact.
  - When the next link starts, or when you `auto resume` hours later, auto looks again and marks each quote fresh, moved, changed or stale, and says if the repository has new commits.
  - The findings have a size budget (12 KB unless you set `{"max_bytes": N}`). A link asked for findings that writes none, or writes one that is refused, fails that attempt with the reason, so its `retries` and fallback get another try (a retry by the same agent continues its own conversation, so only the block is rewritten, not the investigation); if they run out, the chain breaks there, like a missing output file.
  - `auto kat show` shows what a link handed over, and `auto kat check` tests findings yourself. See [Findings (KAT)](docs/guides/chains.md#findings-kat) and [how it works](docs/architecture/kat.md). In [the benchmark](docs/benchmarks/kat/README.md) (171 runs over six tasks, Claude models) the next agent read about a third less with findings than when it started cold, and a fifth less than with a prose findings file, at about the same cost as working alone (inside one session, a Claude Code subagent saves about as much; KAT is for findings that leave the session); it didn't change success rates, and a planted wrong claim misled a cheap fixer once in 9 runs. Good results and bad are both there.
- **Changed: `--check` now runs in addition to a flow's own `check`.** Before, `--check "…"` (and a chain's final check) replaced the flow's `check`, so the flow's own gate was skipped. Now both run, and the run passes only when both pass. `auto resume --recheck` also runs the flow's own check, for flows and chains. If you used `--check` to stand in for a flow's check, the flow's check now runs too.
- **Flow files say what they are.** New flows start with `"auto": "flow/1"`. `auto new`, `auto create` and the chain builder write it, and the shipped flows carry it. Flows without it load exactly as before. A flow written for a newer auto says so plainly instead of half-loading, and a KAT note saved in a flows folder isn't mistaken for a flow.
- **Fixed: agent handover checks the right process.** When a brief says a job is still running, a process with the same program name used to be enough, so a reused process id running a different script passed. Now the arguments must match too, and quoted arguments in a brief are understood.
- **Clearer: an agent out of usage says so.** When an agent CLI stops because its account reached a usage limit, the failure now says exactly that, with the agent's own words about when it resets, instead of an exit code and a page of JSON. Continue later with `auto resume`, or switch agents with `--brand` or `--fallback`.

### 0.2.5

- **Steer a run while it works: `auto note`.** Add a note to a run in progress, and the agent gets it without stopping.
  - With Claude Code, a note arrives right after the agent's next tool call, or just before it finishes.
  - `--now` refuses the agent's next action with your note as the reason, so it changes course at once.
  - `--hard` stops the agent and continues the same conversation with your note, for an agent stuck in one long step. auto shows what that costs first.
  - Other agents get notes at the next natural pause: the next step, link, file or retry.
  - `auto note --list` shows where each note went. Flows that must not be steered set `"live_notes": false`. See [Live notes](docs/guides/live-notes.md).
- **A Run wizard in `auto ui`.** Running a flow is three steps you can move back and forth through:
  1. *What to work on*: This folder, choose files or folders, no files, or the flow's own files.
  2. *Settings*: each variable as its own field, a note, the agent, autonomy, cost cap and tags.
  3. *Review*: what will run, on what, and the equivalent command, then Dry run or Run.

  A step that's missing something says what and how to fix it. `ctrl+r` still runs straight away.
- **Choose where a new flow is saved.** After approving a draft in the Create tab, pick *This auto home*, *Your personal flows* (`~/.auto`), *This project*, another configured folder, or *Browse…* for any folder. You see which files go where before anything is written. If auto wouldn't find them from here, it offers to add the folder. On the command line: `auto create "…" --to DIR` and `auto new NAME --to DIR`.

### 0.2.4

- **Running from `auto ui` just works.** The Run dialog checks that a run can start before leaving the UI. If something is missing, it says so in the dialog with the key that fixes it (*mark a target, or press . to use this folder*; a variable: ctrl+v), instead of leaving the UI to fail. You can pick **this folder** as the target. A **Run** button is reachable with Tab and Enter (ctrl+r still works). After a run, one key takes you back: *enter: back to auto ui · q: quit*.
- **Notes in the UI.** Add a note to any run (ctrl+n in the Run dialog) or to a resume. The note editor wraps, shows every line, takes several lines (alt+enter), and pasting multi-line text no longer submits it halfway.
- **Chain flows from the UI.** Press `c` on a flow to build a chain: add, remove and reorder links, give a link its own agent, model, check or variables, and see what each link hands to the next as you build. Save it (you see the file before it's written) or run it once. `c` on a saved chain edits it, and keeps whatever the builder doesn't show.
- **Fixed: `--var` values that only look like paths.** `--var base=origin/main` used to reach the prompt as `<your folder>/origin/main`, and `"path": false` was ignored. Now `"path": true` or `false` decides. Without either, a value is taken for a path only with evidence (`./a`, `~/a`, `out/report.md`, or a folder that exists), and auto says when it guessed.
- **A run where no agent started isn't offered a resume.** It says "no agent ran: fix the cause above, then run the flow again".
- **Smaller UI fixes:** the resume dialog is left-aligned and plainly worded, and wrapped lines in the details pane keep their indent.

### 0.2.3

- **Continue a failed run instead of starting over.** `auto resume` now works on flow runs, not only chains. The files that worked are kept (not run or paid for again), and each failed one runs again, told why it failed. Add `--note "…"` to say what to do differently, `--recheck` to accept a fix you made by hand without running an agent, or `--continue` to send each failed file back into its own agent conversation. A failed run ends by printing the command, and `--json` reports carry `run_id` and `resume`. See [Resuming a failed run](docs/guides/resuming.md).
- **Interrupted runs resume straight away.** Runs record their units and their process, so after Ctrl+C `auto resume` knows which files were done, which were mid-way (and says so to the agent), and which never started. A run whose process is still alive is never resumed under it.
- **Agents know which commands they may run.** Under `edits`, the prompt lists the flow's `allow_commands`, so a Claude Code, Copilot or Gemini agent doesn't spend its calls on refusals.
- **Safer advice for refused commands.** The suggestion keeps the subcommand (`git -C * log *`, `gh run list *`) and never offers a bare `git *` or `gh *` that would also allow a push. It skips shell keywords such as `for` or `cd`, and points out entries that can change or delete things.
- **Honest read-only folders.** Claude Code blocks file edits in a read-only folder, but not the commands a flow allows. auto now warns when an allowed command could still change one, and `--dry-run` says *file edits blocked; allowed commands aren't checked*.
- **In the dashboard:** a failed run shows *Continue this run* with every resume option, and resumed runs link to where they came from. Kept units aren't counted twice. The re-run command now keeps `--dir`, `--read-dir`, `--note` and the arguments after `--`.
- **In `auto ui`:** when a run fails, the UI offers to continue it (Enter to resume, `n` for a note, `k` to recheck, `c` to continue the conversation), and `R` on the Flows tab brings the offer back. Flow files with errors are listed with the reason instead of disappearing. The details pane shows variables, checks, cost caps, folders and chain links. The Run dialog sets autonomy, a cost cap and tags, asks for a chain's required variables, and keeps your marked files after a dry run.
- **Fixed:** `--note` on `auto resume` now adds to a chain's note instead of replacing it, and `auto resume -j 1` can lower a run's parallelism.

### 0.2.2

- **Read-only folders.** Give an agent a folder it may read but not change: `"dirs": [{"path": "../data", "read_only": true}]` in a flow or chain, or `--read-dir ../data` for one run. Claude Code and Codex enforce it. Gemini and Copilot can't keep a single folder read-only, so auto tells the agent and warns you. `--dry-run` shows which applies, and `auto resume` keeps it.
- **Contradictions caught before you pay.** A read-only folder that contains the work folder, a declared output or a target the flow must edit stops the run before any agent starts.
- **Old failed runs say why too.** Runs recorded before 0.2.0 now show a reason in the dashboard and the run list, worked out from their attempts, or "no reason recorded" when there is nothing to go on. A check stopped by `--timeout` now says "timed out after Ns", and an agent killed by a signal names it.
- **Safer checks.** A `{{placeholder}}` inside `$( … )` or backticks within double quotes is now quoted as one argument, so an unusual file name can never run as a command.
- **Private run history.** Run records hold prompts, variables and agent replies, so they are now readable by you only (`0600`, in a `0700` folder). The agent's temporary skills folder is new and private every time, so another user on a shared machine can't tamper with it.
- **`plan` is truly read-only.** In a `--autonomy plan` run, the flow's `allow_commands` are no longer given to the agent, because an allowed script could still change files. auto warns when it leaves them out.
- **Narrower Copilot permissions.** An allowed `git status*` now becomes Copilot's `shell(git status)` instead of `shell(git)`, so `git push` stays refused. The same applies to `gh`, `npm`, `cargo` and the other tools Copilot matches by subcommand.
- **A friendlier README,** with three complete examples: a first flow in two minutes, a test-suite migration across 60 files, and a bug-to-fix chain with an approval gate.

### 0.2.1

- **`dirs`: give the agent the folders a job needs.** Log folders, shared data, anything outside the work folder: declare them once in a flow or chain (`"dirs": ["../logs"]`), or add them for one run with `--dir` (also `--add-dir` / `--include-directories`). Each agent gets its own flag, so the same flow works with Claude Code, Codex, Copilot and Gemini, in every link of a chain, and `auto resume` keeps them.
- **Credential folders are never shared.** `~/.ssh`, `~/.aws`, `~/.gnupg` and other credential stores (and folders that contain them) are refused, like the root and home folders already were. A folder you name explicitly stops the run instead of being skipped quietly.
- **Clearer refusals.** When a headless agent is refused a command joined with `&&`, `;` or `|`, auto explains that every part needs allowing and names the exact `allow_commands` entries to add. A refused file outside the work folder points you to `dirs`, with the folder to add.
- **A chain's `--dry-run` shows every link:** its folders and its agent command, not just the first link's.
- **Fixed:** a folder whose name contains a comma could be split in two when handed to Gemini.

### 0.2.0

- **Every failed run says why.** A failed run's error used to say only how many units failed ("1 of 1 runs failed"). The reason was in the record, but three levels down. Now the summary carries it: `2 of 5 runs failed; notes.md: no target file was changed`. The dashboard's *Needs attention* list, the run search and anyone reading the run files see it straight away.
- **A `reason` on every failed unit,** in the JSON report (`--json`, `--report`, the GitHub Action) and in the run history. It's the same one-line reason the terminal prints.
- **Comparisons name each agent's failure** (`failed: codex: exit code 1: …; gemini: timed out`), not just the agents' names.
- **Interrupted runs get a reason too.** A run stopped by Ctrl+C, a closed terminal or a crash can't record anything itself, so its record now says that.

### 0.1.9

- **Agents learn to compose.** The agent guide (`auto guide`) and the `auto-flows` skill show how flows, chains, checks and `auto resume --recheck` combine into setup steps, validators, schema checks, approval gates, blind grading and spot checks. Agents build these from what's there instead of scripting around auto. The guide also lists what isn't built in yet.
- **Safer checks.** A placeholder inside a quoted string in a check (`test -s "{{out}}/index.json"`) now works. Before, it broke the path, and a folder name containing `$( )` could run as a command.
- **Variable defaults can use placeholders.** `"out": {"default": "{{path}}.review.md"}` and defaults that refer to other variables now work. Before, the placeholder stayed literal.
- **No crash on a closed pipe.** `auto … | head` stops quietly instead of panicking.
- **Cleaner test suite.** Tests no longer read your own `~/.auto` or start the agent CLIs installed on your computer.

### 0.1.7

- **Blocked commands are reported.** In `edits` mode an agent can't get approval for a shell command that isn't in `allow_commands`, because nobody is there to approve it in a headless run. auto now warns about every refused call, suggests the `allow_commands` entry that fixes it, and lists the calls under `denied` in the JSON report and the Markdown summary.
- **Clearer chain error.** A one-link chain is still refused, and the error now says how to gate a single flow: give it a `check`.

### 0.1.6

- **Agent handover.** Hand work from one agent session to another, same brand or across Claude, Codex, Gemini and Copilot, with every step checked against the repository and the running processes. See [Agent handover](docs/guides/agent-handover.md).
- **Never lose the resume line.** Every agent run prints its conversation (`conversation: cd ~/proj && claude --resume <id>`), and the dashboard shows it with a copy button.
- **Handovers on the dashboard,** and exported commands pre-approve their tools in Claude Code.

### 0.1.5

- **Run tags.** Label runs with `--tag weekly` (or `AUTO_TAGS=ci` in CI), then find and filter them on the dashboard.
- **A richer dashboard,** and fixes from a full code review.

### 0.1.4 (since 0.1.1)

- **First launch asks first,** and agents only get the folders of the files they work on.
- **Retries learn from failures,** and results are honest (`must_edit`, failing checks shown).
- **Chains** with checked handovers and `auto resume`, and **cost limits** with `--max-cost`.
- **The dashboard in the background,** with accurate numbers per agent.

All releases: [releases page](https://github.com/leondavi/auto/releases).

</details>


## Contributing

auto is a single Rust binary. Clone the repo and run `./auto ui`: it builds auto and runs it with this repo as its home. `cargo test` runs the test suite. Adding another agent takes one small folder; see [Adding an agent](docs/architecture/adding-an-agent.md). Bug reports and ideas are welcome in [issues](https://github.com/leondavi/auto/issues).

## License

[MIT](LICENSE): free and open source.

<p align="center"><sub>Set the route once. auto drives the distance.</sub></p>
