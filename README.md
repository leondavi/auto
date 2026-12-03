<p align="center">
  <img src="assets/logo-wordmark.svg" alt="auto — Set the route once. auto drives the distance." width="600">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.2.1"><img alt="Download" src="https://img.shields.io/github/v/release/leondavi/auto?color=debe80&label=download"></a>
  <img alt="Version 0.2.1" src="https://img.shields.io/badge/version-0.2.1-debe80">
  <img alt="macOS" src="https://img.shields.io/badge/macOS-supported-2b2b2b?logo=apple">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-supported-2b2b2b?logo=windows">
  <img alt="Linux" src="https://img.shields.io/badge/Linux-supported-2b2b2b?logo=linux">
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-2b2b2b">
</p>

<p align="center">
  <a href="https://github.com/leondavi/auto/releases/tag/v0.2.1"><b>Download v0.2.1</b></a> ·
  <a href="docs/guides/getting-started.md">Get started</a> ·
  <a href="docs/README.md">Docs</a> ·
  <a href="agent_start_here.md">For AI agents</a>
</p>

---

**auto** turns the jobs you keep giving your AI agent into one-word commands.

Tidy these notes. Review that change. Polish those docs. You explain each job once, as a *flow*: the instructions, your conventions and the files. From then on, one short command runs it with **Claude Code, GitHub Copilot, Gemini, Codex** or any other agent CLI. It works on one file or a hundred, retries what fails, and tells you honestly what happened.

```bash
auto polish_docs --path README.md
```

<table>
<tr><th width="50%">Without auto</th><th width="50%">With auto</th></tr>
<tr>
<td>Retype the instructions every time.<br>Re-explain your conventions.<br>Point at the files, one by one.<br>Watch the run and hope it worked.</td>
<td><b>Set the route once.</b><br>After that, just say "go":<br><code>auto polish_docs --each</code><br>and get a clear ✓ or ✗ for every file.</td>
</tr>
</table>

## Get going in a minute

**1. Install** (macOS / Linux; [other options below](#install)):

```bash
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh
```

You also need at least one agent CLI installed and signed in. `auto --scan` shows the ones auto can find.

**2. Pick how you'd like to start:**

| | |
|---|---|
| 💬 **Just ask your agent** | Paste this into Claude Code, Codex, Gemini CLI or Copilot CLI:<br>*Read https://github.com/leondavi/auto/blob/main/agent_start_here.md (or run `auto guide`). Explain in a few lines what auto is and how it could improve the way we work here. Then start using it: find the jobs I keep asking you for and turn them into auto flows.* |
| 🖥️ **Open the app** | `auto ui`. Pick a flow, pick files, press enter. Three starter flows are ready to try, and your agent can draft new ones in the **Create** tab. |
| 📊 **Watch the dashboard** | `auto dashboard`. Every run on your computer, live in your browser. |

The first time, auto offers to create a folder for your own flows (`~/.auto` on macOS and Linux; on Windows you choose). Nothing is created until you say yes.

## Why people like it

- 🚗 **Short command, long drive.** `auto polish_docs --each` works through a hundred files while you do something else.
- ✍️ **Your agent writes the flows.** Describe the job in plain words. Your agent drafts the flow, and you approve it.
- 🔀 **Any agent, no lock-in.** Switch agents per run, fall back to another one automatically, or compare them side by side on *your* task.
- ✅ **Honest results.** A run that changed nothing, skipped a file it was meant to create, or failed its check is reported as failed, never as "ok".
- 🧩 **Small pieces, big workflows.** Chain flows together, gate each step with a check, and pause for your approval. Then resume without paying twice for what already worked.
- 🏠 **Works where you are:** a friendly terminal app, one-line commands, CI, a live dashboard, or slash commands inside your agent.

## What a flow looks like

A flow is a tiny JSON file. It points at a **prompt** (what to do) and **skills** (your conventions), both plain Markdown:

```json
{
  "description": "Turn meeting notes into a checklist of action items",
  "prompts": ["extract_action_items"],
  "skills": ["action-item-checklist"],
  "must_edit": true
}
```

The file name becomes the command: `flows/meeting_action_items.json` is `auto meeting_action_items`. One skill (say, your writing style) can serve many flows. See [the flow format](docs/technical/flow-format.md) for every option.

## See it in action

**A quick one.** Turn meeting notes into a checklist with owners and due dates:

```bash
auto meeting_action_items --path notes.md
```

```markdown
## Action items
- [ ] **Priya** — Draft the vendor termination notice — due 2026-12-04 ("Friday")
- [ ] **Sam, Lee** — Send the Q1 roadmap deck to leadership — due 2026-12-10
- [ ] **TBD** — Check whether the staging certificate expires before launch — due TBD
```

This flow ships with auto, and an agent wrote it: `auto create "turn meeting notes into a checklist of action items with owners and due dates"` produced the flow, its prompt and its conventions in one go.

**A longer drive.** Proofread and then tighten every page of your docs, four at a time. auto retries failures, hands a page to another agent if needed, and checks the result:

```bash
auto polish_docs --path 'docs/**/*.md' --each --jobs 4 \
                 --retries 1 --fallback codex,gemini --check 'npx markdownlint-cli2 "$AUTO_TARGETS"'
```

```
  ✓ getting-started.md  claude · 38.2s
  ✓ install.md          codex · 51.0s      ← claude failed twice, codex took over
  …
✓ polish_docs 12 of 12 ok · 221.4s · 612k / 24k tokens · $0.8300
```

When a check fails, its output goes into the next attempt's prompt, so the retry fixes what went wrong instead of starting over. The same command works in CI as a single step ([Automation and CI](docs/guides/automation-and-ci.md)).

## Chain small flows into big workflows

Most bigger jobs are a few small flows in a row. Each step works on what the previous one produced, and auto checks every handover:

```bash
auto draft_report -p notes.md --then polish_docs
```

Give a step a `check` and it becomes a validator, a schema check, a scorer, or a gate that waits for your approval. If a step breaks, `auto resume` picks up right there, without paying again for the steps that worked. See [Chains](docs/guides/chains.md).

## Hand work to another agent

Out of usage, context full, or want Codex to finish what Claude started?

```bash
auto handover --to codex
```

The current agent writes a short brief: goal, state, decisions, changed files, open tasks and running jobs. auto checks the brief against the repository. The new agent accepts it, and auto checks that too. Two agents already open? Ask the first to *"use auto to hand this work over"*, then tell the other *"take over amber-otter with auto"*. See [Agent handover](docs/guides/agent-handover.md).

## Every run, live in your browser

`auto dashboard` shows what's running, what it costs, which chains are waiting for you, and what needs your attention.

<p align="center"><img src="assets/dashboard-overview.jpg" alt="The auto dashboard: running flows, activity, chains, tags and recent runs" width="820"></p>

## Safe by default

- 👀 **Preview first.** `--dry-run` prints the exact prompt and command without running anything.
- 📁 **Only the folders it needs.** An agent can reach its work folder and the folders of the files you point it at, never your whole home folder.
- 💸 **Limits you set.** `--max-cost` caps the spend, `--timeout` stops a stuck agent, and agents can't nest endlessly.
- 🚫 **Nothing behind your back.** auto asks before creating its folder, and never changes your settings or flows unless you ask.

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

**Or download an installer** from [release v0.2.1](https://github.com/leondavi/auto/releases/tag/v0.2.1):

| Your computer | File |
|---|---|
| Mac, Apple Silicon | [auto_0.2.1_aarch64.dmg](https://github.com/leondavi/auto/releases/download/v0.2.1/auto_0.2.1_aarch64.dmg) |
| Mac, Intel | [auto_0.2.1_x64.dmg](https://github.com/leondavi/auto/releases/download/v0.2.1/auto_0.2.1_x64.dmg) |
| Windows | [auto_0.2.1_x64-setup.exe](https://github.com/leondavi/auto/releases/download/v0.2.1/auto_0.2.1_x64-setup.exe) |
| Debian / Ubuntu | [auto_0.2.1_amd64.deb](https://github.com/leondavi/auto/releases/download/v0.2.1/auto_0.2.1_amd64.deb) or [auto_0.2.1_arm64.deb](https://github.com/leondavi/auto/releases/download/v0.2.1/auto_0.2.1_arm64.deb) |
| Any Linux | [auto-x86_64-unknown-linux-gnu.tar.gz](https://github.com/leondavi/auto/releases/download/v0.2.1/auto-x86_64-unknown-linux-gnu.tar.gz) or [auto-aarch64-unknown-linux-gnu.tar.gz](https://github.com/leondavi/auto/releases/download/v0.2.1/auto-aarch64-unknown-linux-gnu.tar.gz) |

**Or build from source** (needs [Rust](https://rustup.rs)): `cargo install --git https://github.com/leondavi/auto`

Checksums for every file: [SHA256SUMS](https://github.com/leondavi/auto/releases/download/v0.2.1/SHA256SUMS). `auto --version` tells you which auto you have.

## Everything you can do

| You want to… | Command | Guide |
|---|---|---|
| Browse, create, run and configure | `auto ui` | [Getting started](docs/guides/getting-started.md) |
| Let your agent write a flow | `auto create "…"`, or the **Create** tab | [Creating flows](docs/guides/creating-flows.md) |
| Teach your agents auto's format | `auto teach --user` | [Creating flows](docs/guides/creating-flows.md#inside-your-agents-own-session) |
| Run over many files, in parallel, with retries | `--each --jobs 4 --retries 1 --fallback codex` | [Automation and CI](docs/guides/automation-and-ci.md) |
| Run in GitHub Actions | `uses: leondavi/auto@v0.2.1` | [Automation and CI](docs/guides/automation-and-ci.md#github-actions) |
| Chain flows, then resume if one breaks | `auto draft -p notes.md --then polish_docs`, `auto resume` | [Chains](docs/guides/chains.md) |
| Cap what a run may spend | `--max-cost 2.00` | [Cost limits](docs/guides/chains.md#cost-limits) |
| Find the best agent for a job | `auto compare <flow> -b claude,codex,gemini --judge claude` | [Comparing agents](docs/guides/comparing-agents.md) |
| Use flows inside your agent | `auto export --to claude`, then `/meeting_action_items notes.md` | [Flows inside your agents](docs/guides/flows-inside-agents.md) |
| Hand work to another agent | `auto handover --to codex`, or `/handover` → `/takeover` | [Agent handover](docs/guides/agent-handover.md) |
| Watch every run live | `auto dashboard`, or `w` in `auto ui` | [Dashboard](docs/guides/dashboard.md) |

Under the hood: [architecture](docs/architecture/overview.md) · [flow format](docs/technical/flow-format.md) · [CLI reference](docs/technical/cli-reference.md) · [configuration](docs/technical/configuration.md) · [reports](docs/technical/reports.md).

## For AI agents

Agents use auto too. They find flows (`auto list --json`), preview and run them, read the JSON reports, and compose new flows and chains. Point your agent at [agent_start_here.md](agent_start_here.md), or have it run `auto guide`.

## What's new in 0.2.1

- **`dirs`: give the agent the folders a job needs.** Log folders, shared data, anything outside the work folder: declare them once in a flow or chain (`"dirs": ["../logs"]`), or add them for one run with `--dir` (also `--add-dir` / `--include-directories`). Each agent gets its own flag, so the same flow works with Claude Code, Codex, Copilot and Gemini, in every link of a chain, and `auto resume` keeps them.
- **Credential folders are never shared.** `~/.ssh`, `~/.aws`, `~/.gnupg` and other credential stores (and folders that contain them) are refused, like the root and home folders already were. A folder you name explicitly stops the run instead of being skipped quietly.
- **Clearer refusals.** When a headless agent is refused a command joined with `&&`, `;` or `|`, auto explains that every part needs allowing and names the exact `allow_commands` entries to add. A refused file outside the work folder points you to `dirs`, with the folder to add.
- **A chain's `--dry-run` shows every link:** its folders and its agent command, not just the first link's.
- **Fixed:** a folder whose name contains a comma could be split in two when handed to Gemini.

<details>
<summary><b>Earlier releases</b></summary>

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

auto is a single Rust binary. Clone the repo and run `./auto ui`: it builds auto and runs it with this repo as its home. `cargo test` runs the test suite. Adding another agent takes one small folder; see [Adding an agent](docs/architecture/adding-an-agent.md).

## License

[MIT](LICENSE): free and open source.

<p align="center"><sub>Set the route once. auto drives the distance.</sub></p>
