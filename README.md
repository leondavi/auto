<p align="center">
  <img src="assets/logo-wordmark.svg" alt="auto — Set the route once. auto drives the distance." width="600">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.1.8"><img alt="Download" src="https://img.shields.io/github/v/release/leondavi/auto?color=debe80&label=download"></a>
  <img alt="Version 0.1.8" src="https://img.shields.io/badge/version-0.1.8-debe80">
  <img alt="macOS" src="https://img.shields.io/badge/macOS-supported-2b2b2b?logo=apple">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-supported-2b2b2b?logo=windows">
  <img alt="Linux" src="https://img.shields.io/badge/Linux-supported-2b2b2b?logo=linux">
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-2b2b2b">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.1.8"><b>Download v0.1.8</b></a> ·
  <a href="docs/guides/getting-started.md">Get started</a> ·
  <a href="docs/README.md">Docs</a> ·
  <a href="agent_start_here.md">For AI agents</a>
</p>

---

**auto** saves the jobs you keep giving your AI agent as *flows*. A flow remembers the instructions, your conventions and the files. Then one short command runs the job with **Claude Code, GitHub Copilot, Gemini, Codex** or any agent CLI. It can cover one file or a hundred, with retries and an honest report at the end.

```bash
auto polish_docs --path README.md
```

## Three ways to start

After [installing](#install), pick one:

**1. Just tell your agent.** Paste this into Claude Code, Codex, Gemini CLI or Copilot CLI:

> Read https://github.com/leondavi/auto/blob/main/agent_start_here.md (or run `auto guide`). Explain in a few lines what auto is and how it could improve the way we work here. Then start using it: find the jobs I keep asking you for and turn them into auto flows.

**2. Launch the app.** Pick a flow, pick files, press enter. Three starter flows are ready, and your agent can draft new ones.

```bash
auto ui
```

**3. Open the dashboard.** Every run on your computer, live in your browser: spend, tokens, chains, tags, agent handovers, and what needs your attention.

```bash
auto dashboard
```

## Why auto?

You already ask your agent to do the same jobs again and again: tidy these notes, review that change, polish those docs. Each time you retype the instructions, re-explain your conventions, point at the files and watch the run.

**With auto, you set the route once. After that, you just say "go".**

- **Short command, long drive.** `auto polish_docs --each` works through a hundred files while you do something else.
- **Agents write the flows too.** Describe the job in plain words. Your agent drafts the flow, you review it, and you approve it.
- **Any agent, no lock-in.** Switch agents per run, fall back to another one automatically, or compare them side by side on *your* task.
- **Honest results.** A run that changed nothing, skipped a file it was meant to create, or failed its check is reported as failed, never as "ok".
- **Works where you are:** a friendly terminal UI, one-line commands, CI, a live dashboard, or as native slash commands inside your agent.

## Install

Download the installer for your computer from [release v0.1.8](https://github.com/leondavi/auto/releases/tag/v0.1.8):

| Your computer | File |
|---|---|
| Mac, Apple Silicon | [auto_0.1.8_aarch64.dmg](https://github.com/leondavi/auto/releases/download/v0.1.8/auto_0.1.8_aarch64.dmg) |
| Mac, Intel | [auto_0.1.8_x64.dmg](https://github.com/leondavi/auto/releases/download/v0.1.8/auto_0.1.8_x64.dmg) |
| Windows | [auto_0.1.8_x64-setup.exe](https://github.com/leondavi/auto/releases/download/v0.1.8/auto_0.1.8_x64-setup.exe) |
| Debian / Ubuntu | [auto_0.1.8_amd64.deb](https://github.com/leondavi/auto/releases/download/v0.1.8/auto_0.1.8_amd64.deb) or [auto_0.1.8_arm64.deb](https://github.com/leondavi/auto/releases/download/v0.1.8/auto_0.1.8_arm64.deb) |
| Any Linux | [auto-x86_64-unknown-linux-gnu.tar.gz](https://github.com/leondavi/auto/releases/download/v0.1.8/auto-x86_64-unknown-linux-gnu.tar.gz) or [auto-aarch64-unknown-linux-gnu.tar.gz](https://github.com/leondavi/auto/releases/download/v0.1.8/auto-aarch64-unknown-linux-gnu.tar.gz) |

Or install with one line:

```bash
# macOS / Linux
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh
```

```powershell
# Windows
irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex
```

Or build it from source (needs [Rust](https://rustup.rs)): `cargo install --git https://github.com/leondavi/auto`

You also need at least one agent CLI installed and signed in. Run `auto --scan` to see which ones auto finds. `auto --version` tells you which auto you have.

## Start in 30 seconds

```bash
auto ui
```

That's the whole interface. Browse flows, **create** new ones with your agent, pick files, run them and change settings, with the mouse or the keyboard. Press `?` for every shortcut.

The first time, auto offers to create a folder for your own flows, with three starter flows to try. On macOS and Linux that's `~/.auto`. On Windows you choose the folder, or keep using the current one. Nothing is created until you say yes.

## How a flow works

A flow is a small JSON file that points at a **prompt** (what to do) and **skills** (your conventions):

```json
{
  "description": "Turn meeting notes into a checklist of action items",
  "prompts": ["extract_action_items"],
  "skills": ["action-item-checklist"],
  "must_edit": true
}
```

The file name is the command: `flows/meeting_action_items.json` becomes `auto meeting_action_items`. Prompts and skills are plain Markdown, so one skill (say, your writing style) can serve many flows. See [the flow format](docs/technical/flow-format.md) for every option.

## A simple example

Turn meeting notes into a checklist of action items, with owners and due dates:

```bash
auto meeting_action_items --path notes.md
```

```markdown
## Action items
- [ ] **Priya** — Draft the vendor termination notice — due 2026-12-04 ("Friday")
- [ ] **Sam, Lee** — Send the Q1 roadmap deck to leadership — due 2026-12-10
- [ ] **TBD** — Check whether the staging certificate expires before launch — due TBD
```

This flow ships with auto, and it was **written by an agent**: `auto create "turn meeting notes into a checklist of action items with owners and due dates"` produced the flow, its prompt and its conventions in one go.

## A longer drive

Proofread *and then* tighten every page of your docs. This runs four pages at a time, retries failures, hands over to another agent if needed, and checks the result:

```bash
auto polish_docs --path 'docs/**/*.md' --each --jobs 4 \
                 --retries 1 --fallback codex,gemini --check 'npx markdownlint-cli2 "$AUTO_TARGETS"' \
                 --report report.json
```

```
◆ [1/12] getting-started.md via claude
◆ [2/12] install.md via claude
…
  ✓ getting-started.md  claude · 38.2s
  ✓ install.md          codex · 51.0s      ← claude failed twice, codex took over
  …
✓ polish_docs 12 of 12 ok · 221.4s · 612k / 24k tokens · $0.8300
```

When a check fails, its output shows in your terminal and goes into the next attempt's prompt. The retry fixes what went wrong instead of starting over. The same run works in CI as a single step. See [Automation and CI](docs/guides/automation-and-ci.md).

## Hand work to another agent

Out of usage, context full, or just want Codex to finish what Claude started? Hand the work over — with every step checked:

```bash
auto handover --to codex
```

The agent that did the work writes a short **brief** (goal, state, decisions and dead ends, changed files, open tasks, how to verify, running jobs). auto **checks it against the repository and the running processes**, then the new agent **accepts** it — restating the plan, re-verifying, taking over running jobs and answering open questions — and auto checks that too. Nothing heavy: no transcripts are copied, and both conversations' resume lines are kept (`cd ~/proj && claude --resume <id>`).

Two agents already open? Ask the first to *"use auto to hand this work over"* — it answers with a short name like **amber-otter** — then tell the other *"take over amber-otter with auto"* (or `/handover` and `/takeover`). Have Claude's session id? `auto handover --source claude:<id> --to codex` forks it to write the brief. See **[Agent handover](docs/guides/agent-handover.md)** for every scenario, including handing over running jobs.

## Safe by default

- **Preview first.** `--dry-run` prints the exact prompt and command without running anything.
- **Only the folders it needs.** An agent can reach its work folder, plus the folders of the files you point it at. auto never shares your whole home folder or the filesystem root, even if a path has a typo.
- **No surprises on disk.** auto asks before creating its folder in `auto ui`, and never edits your settings or flows unless you tell it to.
- **Limits.** `--max-cost` caps what a run may spend, `--timeout` stops a stuck agent, and nesting (an agent running auto running an agent…) is capped.

## Everything you can do

| | Command | Guide |
|---|---|---|
| Browse, create, run, configure | `auto ui` | [Getting started](docs/guides/getting-started.md) |
| Let your agent write a flow | `auto create "…"`, or the **Create** tab | [Creating flows](docs/guides/creating-flows.md) |
| Teach your agents auto's format | `auto teach --user` | [Creating flows](docs/guides/creating-flows.md#inside-your-agents-own-session) |
| Many files, parallel runs, retries, fallback | `--each --jobs 4 --retries 1 --fallback codex` | [Automation and CI](docs/guides/automation-and-ci.md) |
| Run in GitHub Actions | `uses: leondavi/auto@v0.1.8` | [Automation and CI](docs/guides/automation-and-ci.md#github-actions) |
| Find which agent is best for this job | `auto compare <flow> -b claude,codex,gemini --judge claude` | [Comparing agents](docs/guides/comparing-agents.md) |
| Use flows inside your agent | `auto export --to claude`, then `/meeting_action_items notes.md` | [Flows inside your agents](docs/guides/flows-inside-agents.md) |
| Hand work to another agent (same or another brand), checked step by step | `auto handover --to codex`, or `/handover` → `/takeover` | [Agent handover](docs/guides/agent-handover.md) |
| Chain flows, with checked handovers and resume | `auto draft -p notes.md --then polish_docs`, then `auto resume` if it breaks | [Chains](docs/guides/chains.md) |
| Cap what a run may spend | `--max-cost 2.00` (auto asks before going over) | [Cost limits](docs/guides/chains.md#cost-limits) |
| Watch every run live in your browser | `auto dashboard` (`--background` keeps it up for 4 hours), or `w` in `auto ui` | [Dashboard](docs/guides/dashboard.md) |

Under the hood: [architecture](docs/architecture/overview.md) · [flow format](docs/technical/flow-format.md) · [CLI reference](docs/technical/cli-reference.md) · [configuration](docs/technical/configuration.md) · [reports](docs/technical/reports.md).

## For AI agents

Agents can use auto too. They discover flows (`auto list --json`), preview and run them, read the JSON reports, and write new flows. Point your agent at [agent_start_here.md](agent_start_here.md), or have it run `auto guide`.

## What's new in 0.1.8

- **Agents learn to compose.** The agent guide (`auto guide`) and the `auto-flows` skill now show how flows, chains, checks and `auto resume --recheck` combine into setup steps, validators, schema checks, approval gates, blind grading and spot checks. Agents build these from what's there instead of scripting around auto. The guide also lists what isn't built in yet.
- **Variable defaults can use placeholders.** `"out": {"default": "{{path}}.review.md"}` and defaults that refer to other variables now work. Before, the placeholder stayed as literal text.
- **No crash on a closed pipe.** `auto … | head` stops quietly (exit 141) instead of panicking.

## What's new in 0.1.7

- **Blocked commands are reported.** In `edits` mode an agent can't get approval for a shell command that isn't in `allow_commands`, because nobody is there to approve it in a headless run. Until now that went unnoticed: the run looked fine while the agent worked around it. auto now warns about every refused call, suggests the `allow_commands` entry that fixes it, and lists the calls under `denied` in the JSON report and the Markdown summary.
- **Clearer chain error.** A one-link chain is still refused, and the error now says how to gate a single flow: give it a `check`.

## What's new in 0.1.6

- **Agent handover.** Hand work from one agent session to another — same brand or across Claude, Codex, Gemini and Copilot — with every step checked against the repository and the running processes. Ask your agent to *"use auto to hand this work over"*; it answers with a short name, and you tell the other agent *"take over amber-otter with auto"* (`auto takeover`). Or drive it all with `auto handover --to codex`, even from a Claude session id. See [Agent handover](docs/guides/agent-handover.md).
- **Never lose the resume line.** Every agent run prints its conversation (`conversation: cd ~/proj && claude --resume <id>`), and the dashboard shows it with a copy button.
- **Handovers on the dashboard.** A new tab with each handover's steps, running jobs, who acts next and what to type.
- **Exported commands pre-approve their tools** in Claude Code (`allowed-tools`), and `/handover` / `/takeover` can be exported with `auto export handover takeover --to claude`.

## What's new in 0.1.5

- **Run tags.** Label runs with `--tag weekly` (or `AUTO_TAGS=ci` in CI), then find and filter them on the dashboard.
- **A richer dashboard,** and fixes from a full code review.

## What's new in 0.1.4 (since 0.1.1)

- **First launch asks first.** `auto ui` asks before creating `~/.auto`. On Windows you choose the folder, or keep using the current one.
- **Safer folder access.** An agent only gets the folders of the files it works on, never your whole home folder or `/`.
- **Retries learn from failures.** A retry or fallback agent is told what went wrong, such as the check's output.
- **Honest results.** Flows that edit in place fail when nothing changed (`must_edit`), and a failing `--check` shows its output in the terminal.
- **Whole decks.** `shape_slide` reshapes every slide of a deck and keeps its markup and scripts intact.
- **Chains.** Run flows one after another (`--then`, or `"chain"` in a flow file). auto checks every handover, stops at the first broken link, and `auto resume` continues from there without paying again for what worked.
- **Cost limits.** `--max-cost` caps a run's spend. In a terminal, auto asks before going over (`--raise-cost` sets the step).
- **Dashboard in the background.** Keep it running for up to 4 hours after you quit, and stop it from the UI or with `auto dashboard --stop`. In `auto ui` it's one click away, top right.
- **Accurate dashboard numbers.** Each agent is credited with only its own attempts, time and cost. Crashed runs no longer grow in duration, and the time-left estimate and the 14-day chart are fixed.
- **Smaller fixes.** `--var` paths are reachable, custom agents get `{targets}`, and `auto show` lists checks, outputs and retries.

All releases: [releases page](https://github.com/leondavi/auto/releases). Checksums for every file: [SHA256SUMS](https://github.com/leondavi/auto/releases/download/v0.1.8/SHA256SUMS).

## Contributing

auto is a single Rust binary. Clone the repo, then run `./auto ui`: it builds and runs auto with this repo as its home. `cargo test` runs the test suite. Adding support for another agent takes one small folder; see [Adding an agent](docs/architecture/adding-an-agent.md).

## License

[MIT](LICENSE): free and open source.

<p align="center"><sub>Set the route once. auto drives the distance.</sub></p>
