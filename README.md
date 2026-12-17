<p align="center">
  <img src="assets/logo-wordmark.svg" alt="auto — Set the route once. auto drives the distance." width="600">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.3.9"><img alt="Download" src="https://img.shields.io/github/v/release/leondavi/auto?color=60a5fa&label=download"></a>
  <a href="https://github.com/leondavi/auto/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/leondavi/auto/ci.yml?branch=main&label=tests&color=8b5cf6"></a>
  <img alt="macOS, Windows, Linux" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-supported-1f2540">
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-1f2540">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.3.9"><b>Download v0.3.9</b></a> ·
  <a href="docs/guides/getting-started.md">Get started</a> ·
  <a href="docs/guides/examples.md">Examples</a> ·
  <a href="docs/benchmarks/README.md">Benchmarks</a> ·
  <a href="docs/README.md">Docs</a> ·
  <a href="agent_start_here.md">For AI agents</a>
</p>

---

<h3 align="center">Explain a job once. Run it with one command, on any agent, on any number of files.</h3>

You probably ask your AI agent for the same things again and again: tidy these docs, fix this kind of bug, check these files against our rules. auto lets you write that job down once, as a **flow**, and run it whenever you like, with Claude Code, GitHub Copilot, Gemini, Codex or any other agent CLI. It checks the result, retries what fails, and tells you plainly what passed and what didn't.

```bash
auto polish_docs --path README.md                     # one file
auto polish_docs --path 'docs/*.md' --each --jobs 4   # every file, four at a time
```

| Without auto | With auto |
|---|---|
| You retype the instructions every time | You write them once, as a flow |
| You re-explain your conventions | They live in a skill every flow shares |
| You watch one file at a time | `--each --jobs 4` works through them all |
| You hope it worked | Every file gets a pass or a fail, with the reason |

## When auto helps, and when it doesn't

We measure this, and publish every run ([benchmarks](#benchmarks)). In short:

| Reach for auto when… | Because |
|---|---|
| The job has many parts (ten logs, twelve contracts, a folder of configs) | Your main agent reads one short report per part instead of every part, so it stays focused and never runs out of room |
| The result has to pass a check | auto runs your tests or validator, and a retry continues where the agent left off, knowing what failed |
| Something broke halfway | `auto resume` redoes only what failed and keeps the rest |
| One agent investigates and another acts | auto checks every quote in the findings against the files before the next agent sees them |
| You run the same job again next week, or in CI | A flow is a file: same prompt, same checks, same report every time |

**Skip it for a quick one-off.** If one agent can do the job in a few minutes, just ask it. Splitting a small job into steps only adds cost, and our benchmarks say so too.

## Quick start

```bash
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh   # macOS, Linux
```

On Windows, or for an installer, see [Install](#install). You also need an agent CLI that's installed and signed in: auto uses your own sign-in, so no API key passes through it. `auto --scan` shows the agents it found.

Then pick the way that suits you:

| Way in | How |
|---|---|
| **Ask your agent** | *"Read https://github.com/leondavi/auto/blob/main/agent_start_here.md, then turn the jobs I keep asking you for into auto flows."* |
| **Open the app** | `auto ui`: pick a starter flow, choose files, review, run |
| **Use the command line** | `auto meeting_action_items --path notes.md --dry-run` shows what would happen, without running anything |

More in [Getting started](docs/guides/getting-started.md).

## How it works

A **flow** is a small JSON file. It names a **prompt** (what to do) and, if you like, **skills** (how you like it done). Both are plain Markdown.

```json
{
  "description": "Turn meeting notes into a checklist of action items",
  "prompts": ["extract_action_items"],
  "skills": ["action-item-checklist"],
  "tools": ["read", "edit"],
  "must_edit": true
}
```

Save it as `flows/meeting_action_items.json` and run `auto meeting_action_items`. You don't have to write flows by hand: `auto create "turn meeting notes into a checklist"` asks your agent to draft one for you to approve.

Every run gets the same safety net:

| | |
|---|---|
| **Honest results** | A run that changed nothing, or didn't write what it should, fails |
| **Checks** | Your tests or linter run after the agent, and a failure fails the run |
| **Retries that remember** | A retry continues the same conversation, told what went wrong |

[Creating flows](docs/guides/creating-flows.md) · [Flow format](docs/technical/flow-format.md) · [Examples](docs/guides/examples.md)

## What you can do with it

| You want to… | How | Guide |
|---|---|---|
| Run a job over many files in parallel | `--each --jobs 4 --retries 1` | [Automation](docs/guides/automation-and-ci.md) |
| Run steps in order, checked at each handover | `"chain": ["diagnose", "fix", "write_pr"]` | [Chains](docs/guides/chains.md) |
| Hand the next step checked findings | `"kat": true` | [KAT findings](docs/guides/chains.md#findings-kat) |
| Wait for a person's approval | a gate check, then `auto resume --recheck` | [Gates](docs/guides/chains.md#waiting-for-a-person) |
| Pick up a failed run | `auto resume --note "…"` | [Resuming](docs/guides/resuming.md) |
| Steer a run while it works | `auto note "…"` | [Live notes](docs/guides/live-notes.md) |
| Find the best agent for a job | `auto compare <flow> -b claude,codex` | [Comparing](docs/guides/comparing-agents.md) |
| Move work to another agent | `auto handover --to codex` | [Handover](docs/guides/agent-handover.md) |
| Use flows as slash commands | `auto export --to claude` | [Inside agents](docs/guides/flows-inside-agents.md) |
| Run in GitHub Actions | `uses: leondavi/auto@v0.3.9` | [CI](docs/guides/automation-and-ci.md#github-actions) |
| See runs, costs and what needs you | `auto dashboard` | [Dashboard](docs/guides/dashboard.md) |

<p align="center"><img src="assets/dashboard-overview.jpg" alt="The auto dashboard: headline numbers, running flows and chains, activity, why attempts failed and spend by flow" width="820"></p>

Every command is in the [CLI reference](docs/technical/cli-reference.md), and everything else in [the docs](docs/README.md).

## Benchmarks

Measured on 693 real agent runs, all on auto 0.3.9 with Claude Code 2.1.319. A hidden check grades every run, and every run is published, good results and bad. Every way ran with the same narrow tools: read, edit and shell only (plus subagents for the subagent way), with no skills and no MCP servers loaded, so one agent alone, subagents and auto are compared like for like.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-longjobs-dark.svg">
  <img src="assets/benchmark-longjobs-light.svg" alt="Main agent's peak context on a long job, mean of 10 runs. Ten bugs in ten modules: all in one agent 128.9k tokens, subagents 27.3k, auto 25.4k. Twelve contracts against a policy: all in one agent 129.3k, subagents 39.8k, auto 26.9k." width="820">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-cost-dark.svg">
  <img src="assets/benchmark-cost-light.svg" alt="Cost per run. Bug fixes: one agent $0.105, subagent $0.229, auto chain $0.263, auto with KAT $0.215. Handing off findings: fixer alone $0.053, prose findings $0.059, subagent $0.057, KAT findings $0.047." width="820">
</picture>

| What we found | The numbers |
|---|---|
| **A long job keeps your main agent focused** | 25–27k tokens with auto, against about 129k doing every part itself, and full marks in 20 of 20 runs against 12 of 20 |
| **Broken work resumes instead of restarting** | `auto resume` costs a third to a fifth of starting over, and less than an agent redoing the work |
| **A retry picks up where it left off** | Retries 28% cheaper than starting over, with fewer turns (7.4 against 11) |
| **Checked findings save the next agent reading** | The fixer read 41k tokens with KAT findings, against 64k alone, and it was the cheapest way |
| **Work one agent already does well stays the same** | Equal quality within ±5 points, at about twice the cost |
| **A small job is cheapest with one agent** | $0.105 a bug fix alone, against $0.215 for the cheapest split |

Every task, its results and the limits: [Benchmarks](docs/benchmarks/README.md).

## Safe by default

- **Preview first:** `--dry-run` shows the exact prompt and command, and runs nothing.
- **Only the folders it needs:** never your home folder or `~/.ssh`.
- **Only the tools it needs:** `"tools": ["read", "edit"]` loads no shell, web, subagents, skills or MCP servers.
- **Only the commands you allow:** a headless run refuses anything outside `allow_commands`.
- **Limits you set:** `--max-cost` caps what a run may spend (Claude Code reports cost; auto says before the run when another agent can't be counted), and `--timeout` stops a stuck agent.
- **Downloads you can check:** every release file has a signed build-provenance attestation (`gh attestation verify <file> --repo leondavi/auto`).

[Safety and permissions](docs/guides/safety.md)

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh    # macOS, Linux
```

```powershell
irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex           # Windows
```

There are also installers (`.dmg`, `.exe`, `.deb`, `.tar.gz`) on the [latest release](https://github.com/leondavi/auto/releases/latest), or you can build from source with `cargo install --git https://github.com/leondavi/auto`.

## For AI agents

Agents use auto too. They list flows with `auto list --json`, run them, read the JSON reports, and write new flows. Start at [agent_start_here.md](agent_start_here.md), or run `auto guide`.

## What's new in 0.3.9

- **Read-only folders are checked after each step,** for agents that can't enforce them, and a changed folder fails the step.
- **Copilot command rules that match,** and a warning before a paid run about anything the chosen agent can't do: command rules it widens, costs it can't count, folders it can't protect.
- **Chains fill in their placeholders and resume after a crash at link 1,** and reports for flows and chains share one shape (`kind`, `id`, `status`) with refused tool calls counted.
- **Fixes from a full review of the engine,** and every benchmark rerun on this version. See [CHANGELOG.md](CHANGELOG.md#039-2026-12-16).

Earlier releases: [CHANGELOG.md](CHANGELOG.md)

## Contributing

auto is a single Rust binary. Clone the repository, run `./auto ui`, then `cargo test`. To add an agent, see [Adding an agent](docs/architecture/adding-an-agent.md). Ideas and issues are welcome in [issues](https://github.com/leondavi/auto/issues).

## License

[MIT](LICENSE)

<p align="center"><sub>Set the route once. auto drives the distance.</sub></p>
