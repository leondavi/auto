<p align="center">
  <img src="assets/logo-wordmark.svg" alt="auto — Set the route once. auto drives the distance." width="600">
</p>

<p align="center">
  <a href="../../releases/latest"><img alt="Download" src="https://img.shields.io/github/v/release/leondavi/auto?color=debe80&label=download"></a>
  <img alt="macOS" src="https://img.shields.io/badge/macOS-supported-2b2b2b?logo=apple">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-supported-2b2b2b?logo=windows">
  <img alt="Linux" src="https://img.shields.io/badge/Linux-supported-2b2b2b?logo=linux">
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-2b2b2b">
</p>

<p align="center">
  <a href="../../releases/latest"><b>Download</b></a> ·
  <a href="docs/guides/getting-started.md">Get started</a> ·
  <a href="docs/README.md">Docs</a>
</p>

---

## Why auto?

You already ask your AI agent to do the same jobs again and again: tidy these notes, review that change, polish those docs. Each time you retype the instructions, re-explain your conventions, point at the files and babysit the run.

**auto lets you set the route once and then just say "go".** A *flow* remembers the instructions, the conventions and the files. After that, one short command drives the whole journey (many files, several passes, retries if the road gets bumpy) with whichever agent you use: **Claude Code, GitHub Copilot, Gemini or Codex**.

- **Short command, long drive.** `auto polish_docs --each` can work through a hundred files while you do something else.
- **Agents write the flows too.** Describe what you want in plain words. Your agent drafts the flow and you approve it, with no prompt engineering needed.
- **Any agent, no lock-in.** Switch agents per run, fall back to another automatically, or compare them side by side on *your* task.
- **Works where you already are:** the friendly UI, one-line commands, CI, or your flows exported as native commands inside your agent.

## For AI agents

Agents can use auto too: they discover flows (`auto list --json`), run them, read the JSON reports, and write new flows. Point your agent at [agent_start_here.md](agent_start_here.md). Installed copies can also run `auto guide` to print the same text.

## See it in 30 seconds

```bash
auto ui
```

That's the whole interface. Browse flows, **create** new ones with your agent, pick files, run them and change settings, with the mouse or the keyboard.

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

The same run works in CI as a single step. See [Automation and CI](docs/guides/automation-and-ci.md).

## Install

| Your computer | Download from the [latest release](../../releases/latest) |
|---|---|
| Mac (Apple Silicon / Intel) | `auto_x.y.z_aarch64.dmg` / `auto_x.y.z_x64.dmg` |
| Windows | `auto_x.y.z_x64-setup.exe` |
| Debian / Ubuntu | `auto_x.y.z_amd64.deb` |

Or install with one line:

```bash
# macOS / Linux
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh
```

```powershell
# Windows
irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex
```

Or build it from source (needs [Rust](https://rustup.rs)):

```bash
cargo install --git https://github.com/leondavi/auto
```

You'll need at least one agent CLI installed and signed in. `auto --scan` shows what you have.

## Everything you can do

| | Command | Guide |
|---|---|---|
| Browse, create, run, configure | `auto ui` | [Getting started](docs/guides/getting-started.md) |
| Let your agent write a flow | `auto create "…"`, or the **Create** tab | [Creating flows](docs/guides/creating-flows.md) |
| Teach your agents auto's format | `auto teach --user` | [Creating flows](docs/guides/creating-flows.md#inside-your-agents-own-session) |
| Many files, parallel runs, retries, fallback | `--each --jobs 4 --retries 1 --fallback codex` | [Automation and CI](docs/guides/automation-and-ci.md) |
| Run in GitHub Actions | `uses: leondavi/auto@v0.1.0` | [Automation and CI](docs/guides/automation-and-ci.md#github-actions) |
| Find which agent is best for this job | `auto compare <flow> -b claude,codex,gemini --judge claude` | [Comparing agents](docs/guides/comparing-agents.md) |
| Use flows inside your agent | `auto export --to claude`, then `/meeting_action_items notes.md` | [Flows inside your agents](docs/guides/flows-inside-agents.md) |
| Watch every run live in your browser | `auto dashboard`, or `w` in `auto ui` | [Dashboard](docs/guides/dashboard.md) |

Under the hood: [architecture](docs/architecture/overview.md) · [flow format](docs/technical/flow-format.md) · [CLI reference](docs/technical/cli-reference.md) · [configuration](docs/technical/configuration.md) · [reports](docs/technical/reports.md).

## Contributing

auto is a single Rust binary. Clone the repo, then run `./auto ui`: it builds and runs auto with this repo as its home. `cargo test` runs the test suite. Adding support for another agent takes one small folder; see [Adding an agent](docs/architecture/adding-an-agent.md).

## License

[MIT](LICENSE): free and open source.

<p align="center"><sub>Set the route once. auto drives the distance.</sub></p>
