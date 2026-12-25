<p align="center">
  <img src="assets/logo-wordmark.svg" alt="auto — Set the route once. auto drives the distance." width="600">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.5.4"><img alt="Download" src="https://img.shields.io/github/v/release/leondavi/auto?color=60a5fa&label=download"></a>
  <a href="https://github.com/leondavi/auto/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/leondavi/auto/ci.yml?branch=main&label=tests&color=8b5cf6"></a>
  <img alt="macOS, Windows, Linux" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-supported-1f2540">
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-1f2540">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.5.4"><b>Download v0.5.4</b></a> ·
  <a href="docs/guides/getting-started.md">Get started</a> ·
  <a href="docs/guides/examples.md">Examples</a> ·
  <a href="docs/benchmarks/README.md">Benchmarks</a> ·
  <a href="docs/README.md">Docs</a> ·
  <a href="https://leondavi.github.io/auto/">Website</a>
</p>

---

<h3 align="center">Hand your AI agent the big jobs. auto checks every piece and keeps what worked.</h3>

<p align="center">Works with Claude Code, GitHub Copilot, Gemini, Codex or any other agent CLI, with your own sign-in.</p>

You've probably seen it happen. You ask an agent to fix "all of them". It does the first six carefully, skims the rest, and says it's done. Nobody ran the tests on file forty. Or the job is small but keeps coming back, every morning or every fifteen minutes, and you're the one who remembers to ask.

An agent is great at one task in one conversation. auto is for everything around that. You write the job down once, as a **flow**. auto then runs it on as many files as you like, with a fresh agent for each file or each small batch. Your own tests decide whether each result counts, not the agent's word. What fails gets retried with the failure in hand, and when something truly breaks, auto tells you plainly and picks up where it stopped, without paying again for what already worked.

## What it looks like

Say 60 test files need to move from `unittest` to `pytest`. By hand, that's a day of careful edits. One agent on all 60 at once runs out of room and stops checking its work. With a flow, each file gets its own fresh agent and must pass its own tests:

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
```

Four files ran at a time, and the whole run stayed under $15. When a file failed its tests, the next attempt got pytest's output, and Codex took over when Claude ran out of tries. One file couldn't be converted safely, so the agent said why instead of guessing. You decide what to do and finish that one file, without paying again for the other 59:

```bash
auto resume --note "move the global into a fixture in conftest.py; the other two files can use it"
```

<details>
<summary><b>The flow behind it</b>: a small JSON file and a prompt in plain Markdown</summary>

<br>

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

`check` is what decides success: the tests, not the agent's word. `must_edit` fails a file the agent didn't actually change. The whole walkthrough is in [Examples](docs/guides/examples.md#2-migrate-a-whole-test-suite-file-by-file-while-you-do-something-else).

</details>

## What else it's good at

### A bug, from investigation to a tested fix

A **chain** runs flows one after another and checks every handover. Here one agent finds the cause and a second one fixes it. With `"kat": true`, the investigator hands the fixer its **findings**: what it saw, each claim quoting a real line of a real file, what it suspects and where to look. auto checks every quote before it travels, so the fixer doesn't start the investigation over.

```json
{
  "description": "Find the cause of a bug, then fix it with a regression test",
  "chain": [
    { "flow": "investigate", "kat": true },
    { "flow": "fix", "check": "python -m pytest -q" }
  ],
  "max_cost": 3
}
```

```text
◆ chain fix_bug · investigate → fix

◆ link 1/2 · investigate  on refunds.py
✓ passes refunds.py (6.2 KB) to fix · findings accepted: 4 claims, 2 hypotheses (2.3 KB of 12.0 KB) · $0.07 so far

◆ link 2/2 · fix  on refunds.py
✓ result: refunds.py (6.4 KB) · check ok · $0.16 so far

✓ chain fix_bug complete · 2 links · 112.4s · $0.16
```

The fix only counts once the whole test suite passes. If the tests fail, the chain stops at that link, keeps the investigation and its findings, and `auto resume` carries on from there. Add a gate between the links and a person approves the diagnosis before any code changes: see [Chains](docs/guides/chains.md) and [this example](docs/guides/examples.md#3-from-bug-report-to-a-tested-fix-with-your-approval-in-the-middle).

### Work that repeats, on a timer

Triage the inbox every 15 minutes, act once CI goes green. Without a timer, an agent waits and looks again in its own conversation, re-reading all of it every time. Instead, it starts a timer, and auto runs the flow, checks it, waits and runs it again:

```bash
auto triage --every 15m --times 8 --max-cost 2 --if 'sh tools/pending.sh'   # no agent starts unless work waits
auto timer status triage --json                                             # runs done, failed and left; time and money left
auto timer wait <id> --next                                                 # return after its next run
```

A timer always has a count, a lifetime (at most 24 hours), one cost cap for all its runs, and it stops after failed runs in a row. A person approves it once, and `--dry-run` shows exactly what it will do. Every run is checked, recorded and resumable, and the work goes on after the agent that started it stops. For a short loop early in a fresh session, the agent's own loop can still be cheaper. See [Timers](docs/guides/timers.md).

### The same flow inside your agent and in CI

A flow isn't locked into auto. `auto export --to claude` turns your flows into Claude Code slash commands (Copilot, Gemini and Codex too), and one step runs a flow in GitHub Actions:

```yaml
- uses: leondavi/auto@v0.5.4
  with:
    flow: unittest_to_pytest
    each: true
    jobs: 4
    install-agents: claude
  env:
    ANTHROPIC_API_KEY: ${{ secrets.ANTHROPIC_API_KEY }}
```

See [Flows inside your agents](docs/guides/flows-inside-agents.md) and [Automation and CI](docs/guides/automation-and-ci.md#github-actions).

## Is it for you?

auto earns its keep when the work is **big** (many files, or several steps that hand over to each other), **must be right** (a test or a script can say whether it worked), or **repeats** (every morning, every fifteen minutes, every pull request).

It isn't worth it for a quick one-off. One agent fixing one small bug is cheaper and just as good, and our [benchmarks](#benchmarks) say so. auto adds checks and structure, not smarts.

## Get started

**1. Install auto.**

```bash
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh    # macOS, Linux
```

```powershell
irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex           # Windows
```

Prefer an installer? `.dmg`, `.exe`, `.deb` and `.tar.gz` are on the [latest release](https://github.com/leondavi/auto/releases/latest), each with a signed build attestation. Or build from source: `cargo install --git https://github.com/leondavi/auto`.

**2. Have an agent CLI installed and signed in.** auto uses your own sign-in, so no API key passes through it.

**3. Pick the way that suits you.**

- **Ask your agent:** *"Read https://github.com/leondavi/auto/blob/main/agent_start_here.md, then turn the jobs I keep asking you for into auto flows."*
- **Open the app:** `auto ui`, then pick a flow, choose files and run it.
- **Try one safely:** `auto meeting_action_items --path notes.md --dry-run` shows the exact prompt and command, and runs nothing.

[Getting started](docs/guides/getting-started.md) takes you through your first flow in a few minutes.

## What you can do

| You want to… | Try | Guide |
|---|---|---|
| Work through many files | `--each --jobs 4`, or `--batch 10` for small ones | [Automation](docs/guides/automation-and-ci.md) |
| Run steps in order, checked at each handover | `"chain": ["investigate", "fix"]` | [Chains](docs/guides/chains.md) |
| Hand the next step checked findings | `"kat": true` | [Findings](docs/guides/chains.md#findings-kat) |
| Pick up a failed run where it stopped | `auto resume` | [Resuming](docs/guides/resuming.md) |
| Run a flow again and again, with no agent waiting | `--every 15m --times 8 --max-cost 2` | [Timers](docs/guides/timers.md) |
| Steer a run while it works | `auto note "…"` | [Live notes](docs/guides/live-notes.md) |
| Try the same flow on several agents | `auto compare <flow> -b claude,codex` | [Comparing agents](docs/guides/comparing-agents.md) |
| Hand a job to another agent session | `auto handover --to codex` | [Agent handover](docs/guides/agent-handover.md) |
| Use your flows as slash commands | `auto export --to claude` | [Inside your agents](docs/guides/flows-inside-agents.md) |
| See every run, its cost and what needs you | `auto dashboard` | [Dashboard](docs/guides/dashboard.md) |

Every command and option is in the [CLI reference](docs/technical/cli-reference.md).

## How it works

A **flow** is a small JSON file. It names a **prompt** (what to do) and, if you like, **skills** (how you like it done), both plain Markdown, plus the tools the agent may load and the check that decides whether a run passed. Save it as `flows/<name>.json` and run `auto <name>`. Or skip the typing: `auto create "turn meeting notes into a checklist"` asks your agent to draft one for you to approve.

When you run it, auto composes the prompt for each file, starts your agent CLI with only the folders, tools and commands the flow allows, runs the check, retries or falls back to another agent when it fails, and writes everything to your run history. A run that broke halfway resumes with `auto resume`, keeping what already worked.

More in [Creating flows](docs/guides/creating-flows.md) and the [architecture overview](docs/architecture/overview.md).

## Safe by default

- **Preview first:** `--dry-run` shows the exact prompt and command, and runs nothing.
- **Only what it needs:** the folders, tools and commands you allow. Never your home folder, `~/.ssh`, or the agent CLIs' own logins and settings, even if a flow asks.
- **Nothing leaves through auto:** auto makes no network calls and has no telemetry. Your prompts go only to the agent CLI you already use, with your own sign-in.
- **Limits you set:** `--max-cost` caps spending, and `--timeout` stops a stuck agent.

More in [Safety and permissions](docs/guides/safety.md).

## Benchmarks

We measure where auto helps and where it doesn't, on real tasks graded by a hidden check, and publish every run, good and bad. The findings numbers were measured again on auto 0.5.4, the cost, retry and recovery numbers on 0.5.3; the long-job and batch numbers are from 0.4.0. Every way of working gets the same narrow tools.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-longjobs-dark.svg">
  <img src="assets/benchmark-longjobs-light.svg" alt="Main agent's peak context on a long job, mean of 10 runs. Ten bugs in ten modules: all in one agent 128.1k tokens, subagents 29.8k, auto 24.6k. Twelve contracts against a policy: all in one agent 128.9k, subagents 37.0k, auto 26.5k." width="820">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-cost-dark.svg">
  <img src="assets/benchmark-cost-light.svg" alt="Cost per run. Bug fixes: one agent $0.079, subagent $0.186, auto chain $0.178, auto with KAT $0.164, auto continuing the conversation $0.134. Handing off findings: fixer alone $0.037, prose findings $0.041, subagent $0.043, KAT findings $0.033." width="820">
</picture>

| | |
|---|---|
| **Long jobs stay focused** | The main agent holds about 25k tokens with auto, against 128k doing every part itself. It gets full marks in 19 of 20 runs against 6 of 20, for no more than subagents cost. |
| **A follow-up keeps what it knows** | A fixer that continues the investigator's conversation costs $0.134 a fix, 25% less than a fresh agent and 28% less than a subagent. |
| **Retries and resumes don't start over** | A retry in its own conversation costs 23% less than starting fresh. `auto resume` costs a tenth of rerunning a broken batch and a fifth of restarting a broken chain. |
| **Small files go faster in groups** | `--batch 10` on 40 config files costs 57% less than one agent per file, and finishes in a third of the time. |
| **Checked findings save the next agent work** | With KAT findings the fixer reads 31% less than working alone, and the whole hand-off is the cheapest way, $0.033 a run. |
| **A small job is still cheapest alone** | One agent fixes a small bug for $0.076. auto adds checks, not smarts, so skip it for quick one-offs. |

New in 0.5.0, the [timer benchmark](docs/benchmarks/timers/README.md): handing a repeated check to a timer cut the main agent's turns from 17–31 to 6–9, and was the cheapest way mid-session. Over 30 and 60 minutes every agent kept checking on schedule, and with a small, fresh context its own loop stayed the cheapest.

Every task, number and limit: [Benchmarks](docs/benchmarks/README.md).

## What's new in 0.5.4

Four reviews went through flows, timers and KAT, the terminal UI and the dashboard. Every finding they reproduced is fixed, with a test.

- **[Flows say what's wrong](CHANGELOG.md#054-2026-12-25):** runs an agent starts now print and report their plan's warnings, and mistakes such as `--each` with no targets or `--timeout 0` are refused before a run is recorded.
- **[Findings cost fewer retries](CHANGELOG.md#054-2026-12-25):** a KAT findings block that is almost JSON is read instead of refused, and the quote check finds escaped strings in code.
- **[Clearer timers](CHANGELOG.md#054-2026-12-25):** the preview warns when the count can't fit the lifetime, and agents check free slots with the short `auto timer status --json`.
- **[A friendlier `auto ui` and dashboard](CHANGELOG.md#054-2026-12-25):** the UI fits narrow screens and wide characters and keeps unsaved settings and notes; the dashboard has a page per timer and says when it isn't updating.

Timers arrived in [0.5.0](CHANGELOG.md#050-2026-12-22): `auto <flow> --every 15m --times 8 --max-cost 2` runs a flow again and again, within a count, a lifetime and one cost cap, approved once.

## For AI agents, and contributing

**Agents use auto too.** Start at [agent_start_here.md](agent_start_here.md), or run `auto guide` for the same text in your terminal. `auto teach` installs a skill that shows your agents how to write flows.

**Contributions are welcome.** auto is a single Rust binary: clone it, run `./auto ui`, then `cargo test`. [CONTRIBUTING.md](CONTRIBUTING.md) explains the rest, and [Adding an agent](docs/architecture/adding-an-agent.md) shows how to support another agent CLI. Please follow the [Code of Conduct](CODE_OF_CONDUCT.md), report security issues as described in [SECURITY.md](SECURITY.md), and find help in [SUPPORT.md](SUPPORT.md) or the [issues](https://github.com/leondavi/auto/issues). [MIT](LICENSE) licensed.

## See it run

<p align="center">
  <img src="assets/dashboard-demo.gif" alt="The auto dashboard: runs, costs, a run's details and timers" width="900">
</p>

<p align="center"><sub><code>auto dashboard</code> shows every run live in your browser: what's running, what it cost, why an attempt failed, and your timers.</sub></p>

<br>

<p align="center"><sub>Set the route once. auto drives the distance.</sub></p>
