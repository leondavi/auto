<p align="center">
  <img src="assets/logo-wordmark.svg" alt="auto — Set the route once. auto drives the distance." width="600">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.3.6"><img alt="Download" src="https://img.shields.io/github/v/release/leondavi/auto?color=60a5fa&label=download"></a>
  <a href="https://github.com/leondavi/auto/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/leondavi/auto/ci.yml?branch=main&label=tests&color=8b5cf6"></a>
  <img alt="macOS, Windows, Linux" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-supported-1f2540">
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-1f2540">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.3.6"><b>Download v0.3.6</b></a> ·
  <a href="docs/guides/getting-started.md">Get started</a> ·
  <a href="docs/guides/examples.md">Examples</a> ·
  <a href="docs/benchmarks/README.md">Benchmarks</a> ·
  <a href="docs/README.md">Docs</a> ·
  <a href="agent_start_here.md">For AI agents</a>
</p>

---

<h3 align="center">Explain a job once. Run it with one command, on any agent, on any number of files.</h3>

auto saves the jobs you keep giving your AI agent as **flows**. Each one runs with Claude Code, GitHub Copilot, Gemini, Codex or another agent CLI. auto checks the result, retries what fails, and gives you a pass or fail for every file.

```bash
auto polish_docs --path README.md                     # one file
auto polish_docs --path 'docs/*.md' --each --jobs 4   # every file, four at a time
```

| Without auto | With auto |
|---|---|
| Retype the instructions every time | Write them once, as a flow |
| Re-explain your conventions | Keep them in a skill that every flow shares |
| Babysit one file at a time | `--each --jobs 4` works through them all |
| Hope it worked | Pass or fail for every file, with the reason |

## Quick start

```bash
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh   # macOS, Linux
```

Windows and installers: [Install](#install). You also need an agent CLI that's installed and signed in. auto uses your sign-in, so no API key passes through auto. `auto --scan` lists the agents it finds.

Then pick a way in:

| Way in | How |
|---|---|
| **Ask your agent** | *"Read https://github.com/leondavi/auto/blob/main/agent_start_here.md, then turn the jobs I keep asking you for into auto flows."* |
| **Open the app** | `auto ui`: pick a starter flow, choose files, review, run |
| **Use the CLI** | `auto meeting_action_items --path notes.md --dry-run` previews without running |

More in [Getting started](docs/guides/getting-started.md).

## How it works

A **flow** is a small JSON file. It names a **prompt** (what to do) and, optionally, **skills** (how you like it done). Both are plain Markdown.

```json
{
  "description": "Turn meeting notes into a checklist of action items",
  "prompts": ["extract_action_items"],
  "skills": ["action-item-checklist"],
  "tools": ["read", "edit"],
  "must_edit": true
}
```

Save it as `flows/meeting_action_items.json` and run `auto meeting_action_items`. You don't have to write flows by hand: `auto create "turn meeting notes into a checklist"` has your agent draft one for you to approve.

Every run gets the same safety net:

| | |
|---|---|
| **Honest results** | A run that changed nothing, or skipped its outputs, fails |
| **Checks** | Your tests or linter run after the agent; a failure fails the run |
| **Retries that learn** | The next attempt is told what went wrong |

[Creating flows](docs/guides/creating-flows.md) · [Flow format](docs/technical/flow-format.md) · [Examples](docs/guides/examples.md)

## What you can do with it

| You want to… | How | Guide |
|---|---|---|
| Run a job over many files in parallel | `--each --jobs 4 --retries 1` | [Automation](docs/guides/automation-and-ci.md) |
| Run steps in order, checked at each handover | `"chain": ["diagnose", "fix", "write_pr"]` | [Chains](docs/guides/chains.md) |
| Hand the next step checked findings | `"kat": true` | [KAT findings](docs/guides/chains.md#findings-kat) |
| Wait for a person's approval | a gate check, then `auto resume --recheck` | [Gates](docs/guides/chains.md#waiting-for-a-person) |
| Continue a failed run | `auto resume --note "…"` | [Resuming](docs/guides/resuming.md) |
| Steer a run while it works | `auto note "…"` | [Live notes](docs/guides/live-notes.md) |
| Find the best agent for a job | `auto compare <flow> -b claude,codex` | [Comparing](docs/guides/comparing-agents.md) |
| Move work to another agent | `auto handover --to codex` | [Handover](docs/guides/agent-handover.md) |
| Use flows as slash commands | `auto export --to claude` | [Inside agents](docs/guides/flows-inside-agents.md) |
| Run in GitHub Actions | `uses: leondavi/auto@v0.3.6` | [CI](docs/guides/automation-and-ci.md#github-actions) |
| Watch runs, costs and what needs you | `auto dashboard` | [Dashboard](docs/guides/dashboard.md) |

<p align="center"><img src="assets/dashboard-overview.jpg" alt="The auto dashboard: running flows, activity, chains, tags and recent runs" width="820"></p>

Every command: [CLI reference](docs/technical/cli-reference.md). Everything else: [the docs](docs/README.md).

## Benchmarks

Measured on 641 real agent runs. Every run is published, good results and bad.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-cost-dark.svg">
  <img src="assets/benchmark-cost-light.svg" alt="Cost per run in each round of the benchmarks. Context benchmark, every tool loaded, then narrow tools (0.3.3), then engine fixes (0.3.4): one agent $0.196, $0.113, $0.117; subagent $0.345, $0.228, $0.231; auto chain $0.438, $0.311, $0.277; auto with KAT $0.373, $0.288, $0.235. KAT benchmark, every tool loaded then narrow tools: fixer alone $0.090 to $0.071, prose findings $0.108 to $0.063, subagent $0.113 to $0.058, KAT findings $0.094 to $0.049." width="820">
</picture>

| Finding | Result |
|---|---|
| **Narrow tools are the cheapest win** | Each agent starts ~13k tokens lighter; cost falls 21–49% |
| **KAT findings save the next agent's reading** | The fixer read 40k tokens with KAT findings, against 74k alone |
| **auto keeps a long job's main context small** | 22–24k tokens with auto, against 35–64k doing every part itself |
| **A KAT chain costs what a subagent costs** | $0.235 a run against $0.231, after 0.3.4's engine fixes (was $0.288) |
| **Retries continue the conversation** | 15 of 15 passed, retries 38% cheaper; starting over passed 13 of 15 |
| **One agent is best for a small job** | Best on most tasks; chains cost 1.4–3.4 times as much for the same quality |

Every task, its results and the limits: [Benchmarks](docs/benchmarks/README.md).

## Safe by default

- **Preview first:** `--dry-run` shows the exact prompt and command, and runs nothing.
- **Only the folders it needs:** never your home folder or `~/.ssh`.
- **Only the tools it needs:** `"tools": ["read", "edit"]` loads no shell, web, subagents, skills or MCP servers.
- **Only the commands you allow:** headless runs refuse anything outside `allow_commands`.
- **Limits you set:** `--max-cost` caps spend, and `--timeout` stops a stuck agent.

[Safety and permissions](docs/guides/safety.md)

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh    # macOS, Linux
```

```powershell
irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex           # Windows
```

You can also use installers (`.dmg`, `.exe`, `.deb`, `.tar.gz`) from the [latest release](https://github.com/leondavi/auto/releases/latest), or build from source with `cargo install --git https://github.com/leondavi/auto`.

## For AI agents

Agents use auto too. They list flows with `auto list --json`, run them, read the JSON reports, and compose new flows. Start at [agent_start_here.md](agent_start_here.md), or run `auto guide`.

## What's new in 0.3.6

- **Release builds pinned to exact code:** every workflow action is pinned to a commit, so the signed provenance of each download can't be redirected by a moved tag.
- **Benchmarks, easier to read:** one chart for every round, and a guide on the website to what each benchmark asks.

In 0.3.5: continued conversations are no longer charged twice, retries that continue the conversation were measured (15 of 15 passed, 38% cheaper), and every download can be checked with `gh attestation verify`. [CHANGELOG.md](CHANGELOG.md)

## Contributing

auto is a single Rust binary. Clone the repository and run `./auto ui`, then `cargo test`. To add an agent, see [Adding an agent](docs/architecture/adding-an-agent.md). Issues and ideas are welcome in [issues](https://github.com/leondavi/auto/issues).

## License

[MIT](LICENSE)

<p align="center"><sub>Set the route once. auto drives the distance.</sub></p>
