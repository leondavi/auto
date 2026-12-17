<p align="center">
  <img src="assets/logo-wordmark.svg" alt="auto — Set the route once. auto drives the distance." width="600">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.4.0"><img alt="Download" src="https://img.shields.io/github/v/release/leondavi/auto?color=60a5fa&label=download"></a>
  <a href="https://github.com/leondavi/auto/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/leondavi/auto/ci.yml?branch=main&label=tests&color=8b5cf6"></a>
  <img alt="macOS, Windows, Linux" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-supported-1f2540">
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-1f2540">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.4.0"><b>Download v0.4.0</b></a> ·
  <a href="docs/guides/getting-started.md">Get started</a> ·
  <a href="docs/guides/examples.md">Examples</a> ·
  <a href="docs/benchmarks/README.md">Benchmarks</a> ·
  <a href="docs/README.md">Docs</a> ·
  <a href="https://leondavi.github.io/auto/">Website</a>
</p>

---

<h3 align="center">Explain a job once. Run it with one command, on any agent, on any number of files.</h3>

You probably ask your AI agent for the same things again and again: tidy these docs, fix this kind of bug, check these files against our rules. With auto you write that job down once, as a **flow**, and run it whenever you like, with Claude Code, GitHub Copilot, Gemini, Codex or any other agent CLI. auto checks the result, retries what fails, and tells you plainly what passed.

```bash
auto polish_docs --path README.md                      # one file
auto polish_docs --path 'docs/*.md' --each --jobs 4    # every file, four at a time
```

## Get started

```bash
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh   # macOS, Linux
```

Windows and installers are under [Install](#install). You also need an agent CLI that's installed and signed in: auto uses your own sign-in, so no API key passes through it.

Then pick the way that suits you:

- **Ask your agent:** *"Read https://github.com/leondavi/auto/blob/main/agent_start_here.md, then turn the jobs I keep asking you for into auto flows."*
- **Open the app:** `auto ui`, then pick a flow, choose files and run it.
- **Try one safely:** `auto meeting_action_items --path notes.md --dry-run` shows what would happen and runs nothing.

[Getting started](docs/guides/getting-started.md) takes you through your first flow in a few minutes.

## How it works

A **flow** is a small JSON file. It names a **prompt** (what to do) and, if you like, **skills** (how you like it done), both plain Markdown:

```json
{
  "description": "Turn meeting notes into a checklist of action items",
  "prompts": ["extract_action_items"],
  "skills": ["action-item-checklist"],
  "tools": ["read", "edit"],
  "must_edit": true
}
```

Save it as `flows/meeting_action_items.json` and run `auto meeting_action_items`. Or skip the typing: `auto create "turn meeting notes into a checklist"` asks your agent to draft one for you to approve.

Every run is checked (your tests or validator decide, not the agent), a retry picks up where the failed attempt left off, and a run that broke halfway resumes with `auto resume`, keeping what already worked. More in [Creating flows](docs/guides/creating-flows.md).

## What you can do

| You want to… | Try | Guide |
|---|---|---|
| Work through many files | `--each --jobs 4`, or `--batch 10` for small ones | [Automation](docs/guides/automation-and-ci.md) |
| Run steps in order, checked at each handover | `"chain": ["investigate", "fix"]` | [Chains](docs/guides/chains.md) |
| Hand the next step checked findings | `"kat": true` | [Findings](docs/guides/chains.md#findings-kat) |
| Pick up a failed run | `auto resume` | [Resuming](docs/guides/resuming.md) |
| Steer a run while it works | `auto note "…"` | [Live notes](docs/guides/live-notes.md) |
| Run in GitHub Actions | `uses: leondavi/auto@v0.4.0` | [CI](docs/guides/automation-and-ci.md#github-actions) |
| See every run, its cost and what needs you | `auto dashboard` | [Dashboard](docs/guides/dashboard.md) |

There's more (comparing agents, handing work between them, flows as slash commands) in [the docs](docs/README.md) and the [CLI reference](docs/technical/cli-reference.md).

<p align="center"><img src="assets/dashboard-overview.jpg" alt="The auto dashboard: headline numbers, running flows and chains, activity, why attempts failed and spend by flow" width="820"></p>

## Benchmarks

We measure where auto helps and where it doesn't, on real tasks graded by a hidden check, and publish every run. All runs are on auto 0.4.0 with Claude Code, and every way of working gets the same narrow tools.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-longjobs-dark.svg">
  <img src="assets/benchmark-longjobs-light.svg" alt="Main agent's peak context on a long job, mean of 10 runs. Ten bugs in ten modules: all in one agent 128.1k tokens, subagents 29.8k, auto 24.6k. Twelve contracts against a policy: all in one agent 128.9k, subagents 37.0k, auto 26.5k." width="820">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-cost-dark.svg">
  <img src="assets/benchmark-cost-light.svg" alt="Cost per run. Bug fixes: one agent $0.077, subagent $0.184, auto chain $0.190, auto with KAT $0.163, auto continuing the conversation $0.137. Handing off findings: fixer alone $0.037, prose findings $0.040, subagent $0.043, KAT findings $0.033." width="820">
</picture>

| | |
|---|---|
| **Long jobs stay focused** | The main agent holds about 25k tokens with auto, against 128k doing every part itself. It gets full marks in 19 of 20 runs against 6 of 20, for no more than subagents cost. |
| **A follow-up keeps what it knows** | A fixer that continues the investigator's conversation costs $0.137 a fix, 28% less than a fresh agent. |
| **Retries and resumes don't start over** | A retry in its own conversation costs 31% less than starting fresh, and `auto resume` costs about a fifth of a rerun. |
| **Small files go faster in groups** | `--batch 10` on 40 config files costs 57% less than one agent per file, and finishes in a third of the time. |
| **A small job is still cheapest alone** | One agent fixes a small bug for $0.077. auto adds checks, not smarts, so skip it for quick one-offs. |

Every task, number and limit: [Benchmarks](docs/benchmarks/README.md).

## Safe by default

- **Preview first:** `--dry-run` shows the exact prompt and command, and runs nothing.
- **Only what it needs:** the folders, tools and commands you allow, never your home folder or `~/.ssh`.
- **Limits you set:** `--max-cost` caps spending, and `--timeout` stops a stuck agent.

More in [Safety and permissions](docs/guides/safety.md).

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh    # macOS, Linux
```

```powershell
irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex           # Windows
```

Installers (`.dmg`, `.exe`, `.deb`, `.tar.gz`) are on the [latest release](https://github.com/leondavi/auto/releases/latest), each with a signed build attestation. Or build from source: `cargo install --git https://github.com/leondavi/auto`.

## What's new in 0.4.0

Cheaper everyday work, with the same checks:

- **A chain step can continue the previous step's conversation** (`"session": "continue"`), so a fixer doesn't re-read what the investigator just read.
- **Claude Code steps use the 5-minute prompt cache,** which made every way of working with auto about a quarter cheaper.
- **`--batch N`** gives each agent a few files instead of one.
- **A retry sees all of a long failing check,** saved where the agent can search it.
- **A new dashboard** (chains as a pipeline, live findings, compare two runs) and **a richer `auto ui`** (a Runs tab, live notes, more run options).

Everything else is in the [CHANGELOG](CHANGELOG.md).

## For AI agents, and contributing

Agents use auto too: start at [agent_start_here.md](agent_start_here.md), or run `auto guide`.

auto is a single Rust binary. Clone it, run `./auto ui`, then `cargo test`. To add an agent CLI, see [Adding an agent](docs/architecture/adding-an-agent.md). Ideas and issues are welcome in [issues](https://github.com/leondavi/auto/issues). [MIT](LICENSE) licensed.

<p align="center"><sub>Set the route once. auto drives the distance.</sub></p>
