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
  <a href="docs/guides/examples.md">Examples</a> ·
  <a href="docs/benchmarks/README.md">Benchmarks</a> ·
  <a href="docs/README.md">Docs</a> ·
  <a href="agent_start_here.md">For AI agents</a>
</p>

---

**auto turns the jobs you keep giving your AI agent into one-word commands.**

Tidy these notes. Review that change. Migrate those tests. You explain a job once, as a *flow*. From then on, one short command runs it with **Claude Code, GitHub Copilot, Gemini, Codex** or any other agent CLI, on one file or a hundred. auto checks the result, retries what fails, and tells you honestly what happened.

```bash
auto polish_docs --path README.md
```

| Without auto | With auto |
|---|---|
| Retype the instructions every time. | Write them once, as a flow. |
| Re-explain your conventions. | Conventions live in a skill that every flow can share. |
| Point at files one by one, and babysit each run. | `auto polish_docs --each --jobs 4` works through them all. |
| Hope it worked. | A clear pass or fail for every file, with the reason. |

## Quick start

**1. Install** (macOS and Linux; [Windows and installers](#install)):

```bash
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh
```

You also need an agent CLI, such as Claude Code, Codex, Gemini CLI or Copilot CLI, installed and signed in. auto uses your own sign-in: no API key goes through auto. `auto --scan` shows which agents it finds.

**2. Pick a way in:**

- **Ask your agent.** Paste: *Read https://github.com/leondavi/auto/blob/main/agent_start_here.md (or run `auto guide`). Explain in a few lines how auto could help the way we work here, then turn the jobs I keep asking you for into auto flows.*
- **Open the app.** `auto ui` opens a terminal app with three starter flows. Pick one, choose what to work on, review, and run.
- **Use the command line.** `auto meeting_action_items --path notes.md --dry-run` shows exactly what would run, without running it.

The first time, auto asks before it creates a folder for your flows (`~/.auto` on macOS and Linux). More in [Getting started](docs/guides/getting-started.md).

## How it works

A **flow** is a small JSON file. It names a **prompt** (what to do) and, optionally, **skills** (how you like it done). Prompts and skills are plain Markdown.

```json
{
  "description": "Turn meeting notes into a checklist of action items",
  "prompts": ["extract_action_items"],
  "skills": ["action-item-checklist"],
  "tools": ["read", "edit"],
  "must_edit": true
}
```

Saved as `flows/meeting_action_items.json`, it runs as `auto meeting_action_items`. Keep flows in `~/.auto`, or in a repository next to an `auto.config.json` so the team shares them. You don't have to write them by hand: `auto create "turn meeting notes into a checklist with owners"` has your agent draft one for you to approve.

Every run gets the same safety net:

- **Honest results.** A run that changed nothing (`must_edit`) or didn't write its files (`outputs`) fails. An agent that can't finish says why.
- **Checks.** `check` runs your tests, linter or schema check after the agent. If it fails, the run fails.
- **Retries that learn.** The next attempt is told what went wrong, including the check's output.

Learn more: [Creating flows](docs/guides/creating-flows.md) · [Flow format](docs/technical/flow-format.md) · [Examples](docs/guides/examples.md), from a two-minute first flow to a 60-file test migration and a bug-fix chain with an approval gate.

## What you can do with it

| You want to… | How | Guide |
|---|---|---|
| Run a job over many files, in parallel | `--each --jobs 4 --retries 1` | [Automation and CI](docs/guides/automation-and-ci.md) |
| Run steps in order, with a check at each handover | a chain: `"chain": ["diagnose", "fix", "write_pr"]` | [Chains](docs/guides/chains.md) |
| Hand the next step checked findings, not a summary | `"kat": true` on the investigating link | [Findings (KAT)](docs/guides/chains.md#findings-kat) |
| Wait for a person's approval mid-chain | a gate check, then `auto resume --recheck` | [Chains](docs/guides/chains.md#waiting-for-a-person) |
| Continue a failed run, keeping what worked | `auto resume`, with `--note "…"` | [Resuming](docs/guides/resuming.md) |
| Steer a run while it works | `auto note "…"` | [Live notes](docs/guides/live-notes.md) |
| Find the best agent for a job | `auto compare <flow> -b claude,codex --judge claude` | [Comparing agents](docs/guides/comparing-agents.md) |
| Move work to another agent | `auto handover --to codex` | [Agent handover](docs/guides/agent-handover.md) |
| Use flows as slash commands in your agent | `auto export --to claude` | [Flows inside your agents](docs/guides/flows-inside-agents.md) |
| Run in GitHub Actions | `uses: leondavi/auto@v0.3.3` | [Automation and CI](docs/guides/automation-and-ci.md#github-actions) |
| Watch every run, its cost and what needs you | `auto dashboard` | [Dashboard](docs/guides/dashboard.md) |

<p align="center"><img src="assets/dashboard-overview.jpg" alt="The auto dashboard: running flows, activity, chains, tags and recent runs" width="820"></p>

Every command and flag: [CLI reference](docs/technical/cli-reference.md). Everything else: [the docs](docs/README.md).

## Benchmarks

We measure auto on real agent runs, and publish every run, good and bad. The latest rerun narrowed each flow to the tools its agent needs:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-cost-dark.svg">
  <img src="assets/benchmark-cost-light.svg" alt="Cost per run before and after least-privilege tools. Context benchmark: one agent $0.196 to $0.113, subagent $0.345 to $0.228, auto chain $0.438 to $0.311, auto with KAT $0.373 to $0.288. KAT benchmark: fixer alone $0.090 to $0.071, prose findings $0.108 to $0.063, subagent $0.113 to $0.058, KAT findings $0.094 to $0.049." width="820">
</picture>

- **Narrow tools cut cost 21–49%.** Every Claude Code agent started about 13k tokens lighter, and nothing passed less.
- **KAT findings cut what the next agent reads by nearly half.** The fixer read 40k tokens with KAT findings, against 74k on its own, and the KAT chain was the cheapest way to do the job.
- **For a small job, one agent is cheapest.** Split work when the evidence is expensive to find, or when it crosses sessions or agents.
- **auto keeps the main agent's context small, not its answers better.** Handing the parts of a long job to auto kept a main agent's context at 22–24k tokens instead of 35–64k. On work one agent already does well, auto's checks and chains were shown to make no difference to quality, at about twice the cost.

The findings and their limits: [Benchmarks](docs/benchmarks/README.md).

## Safe by default

- **Preview first.** `--dry-run` shows the exact prompt and agent command, and runs nothing.
- **Only the folders it needs.** Its targets and the folders you list, optionally read-only. Never your home folder or `~/.ssh`.
- **Only the tools it needs.** `"tools": ["read", "edit"]` loads no shell, web, subagents or MCP servers.
- **Only the commands you allow.** In a headless run, commands outside `allow_commands` are refused.
- **Limits you set.** `--max-cost` caps the spend, and `--timeout` stops a stuck agent.

Details, and where the protections end: [Safety and permissions](docs/guides/safety.md).

## Install

```bash
# macOS / Linux
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh
```

```powershell
# Windows
irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex
```

Or download an installer (`.dmg`, `.exe`, `.deb`, `.tar.gz`) from the [latest release](https://github.com/leondavi/auto/releases/latest), or build from source with `cargo install --git https://github.com/leondavi/auto`. See [Getting started](docs/guides/getting-started.md#1-install-auto).

## For AI agents

Agents use auto too: they find flows (`auto list --json`), run them, read the JSON reports, and compose new flows and chains. Point your agent at [agent_start_here.md](agent_start_here.md), or have it run `auto guide`.

## What's new in 0.3.3

- **Least privilege:** a flow's `tools` lists the only tools its agent loads. Safer, and 21–49% cheaper in the benchmarks.
- **Fewer refused commands:** agents are told what a headless run refuses, and to read and search with their file tools.
- **Faster on large repositories:** files over 8 MB are compared by size and time instead of being read whole.
- **Fixed:** the next agent can now read a trimmed KAT packet's whole version.

Every release: [CHANGELOG.md](CHANGELOG.md).

## Contributing

auto is a single Rust binary. Clone the repo and run `./auto ui`: it builds auto and runs it with this repo as its home. `cargo test` runs the tests. Adding another agent takes one small folder: see [Adding an agent](docs/architecture/adding-an-agent.md). Bug reports and ideas are welcome in [issues](https://github.com/leondavi/auto/issues).

## License

[MIT](LICENSE): free and open source.

<p align="center"><sub>Set the route once. auto drives the distance.</sub></p>
