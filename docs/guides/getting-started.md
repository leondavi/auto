# Getting started

This takes about five minutes. You need one agent CLI installed — Claude Code, GitHub Copilot CLI, Gemini CLI or Codex — and signed in.

## 1. Install auto

Download the installer for your computer from the [latest release](https://github.com/leondavi/auto/releases/latest):

| Your computer | File |
|---|---|
| Mac (Apple Silicon) | `auto_x.y.z_aarch64.dmg` |
| Mac (Intel) | `auto_x.y.z_x64.dmg` |
| Windows | `auto_x.y.z_x64-setup.exe` |
| Debian / Ubuntu | `auto_x.y.z_amd64.deb` or `auto_x.y.z_arm64.deb` |
| Any Linux | `auto-x86_64-unknown-linux-gnu.tar.gz` or `auto-aarch64-unknown-linux-gnu.tar.gz` |

Each release also has `SHA256SUMS`, the checksums for every file. `auto --version` tells you which auto you have.

Or use one line in a terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh     # macOS / Linux
```

```powershell
irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex           # Windows
```

Or build from source with [Rust](https://rustup.rs): `cargo install --git https://github.com/leondavi/auto`.

## 2. Open the UI

```bash
auto ui
```

The first time, auto offers to create a folder for your flows, with three starter flows to try: `~/.auto` on macOS and Linux, a folder you choose on Windows (or you can keep using the repository folder). The UI has six tabs — click them or press `1`–`6`:

| Tab | What you do there |
|---|---|
| **Flows** | Pick a flow and press `enter` to run it, step by step (see below). Press `p` to see the exact prompt (every link of a chain) and `x` to export a flow into your agents. A flow file with a mistake is listed in red with the reason; press `e` to fix it. The details show how the flow's last run went; if it failed, press `R` to continue it (see below). |
| **Create** | Describe a new flow in plain words; your agent drafts it; you approve. |
| **Prompts** / **Skills** | Read what each flow sends to the agent. |
| **Brands** | See which agent CLIs you have and pick your default. |
| **Settings** | Choose folders, defaults, and anything else. |

Everything works with the mouse as well as the keyboard. Press `?` for all keys.

**Running a flow.** `enter` on a flow opens the Run wizard: three steps, shown at the top as **1 What to work on › 2 Settings › 3 Review**. `→` or `enter` on **Next** goes forward, `←` or `esc` goes back, and nothing you chose is lost on the way. You can also click a step you have already reached.

1. **What to work on.** Pick **This folder** (the folder you opened the UI in, also `.`), or **Choose files or folders…**, which opens a file browser: `space` marks a file or folder, `enter` opens a folder, typing filters, and `esc` brings you back with your marks kept. A flow that needs no files offers **No files**, and a flow with its own `files` offers **The flow's own files**. The line at the top always says what the run will work on. With several files you can also switch to **one run per file**.
2. **Settings.** One field per variable the flow (or chain) needs, with its description and its default; required ones are marked `*`. Then the note for the agent (added to every prompt, like `--note`), the agent, the autonomy, parallel runs (with one run per file), a cost cap and tags. Defaults are shown as they are, so change only what you need: `↑`/`↓` move, `enter` edits or switches a value.
3. **Review.** What will happen: the flow (or the chain and its links), what it works on, the agent and model, the autonomy, the folders it may use (read-only ones marked), its outputs and checks, your note, any warnings, and the same run as a command line. Press **▶ Run**, or **Dry run** to see what would be sent without running anything.

If a step is missing something, **Next** stays dimmed and the wizard says what and how to fix it (for example "this flow needs something to work on: pick This folder or choose files", or "out is required"). `ctrl+r` runs and `ctrl+d` dry-runs from any step when nothing is missing; otherwise they take you to the step that needs attention. The UI stays open until the run can start. After a dry run, `enter` on the same flow opens the wizard with everything you chose.

The note box wraps and shows every line: `enter` keeps the note, `esc` goes back, and `alt+enter` or `ctrl+j` starts a new line. Pasted text goes in as it is.

The UI steps aside while the flow runs, so its output streams to your terminal. It starts with a line saying what runs on what. When the run finishes, press `enter` to go back to the UI or `q` to quit.

If that run failed or was interrupted, the UI offers to continue it (the same as `auto resume`). Whatever worked is kept, and the rest runs again, told why it stopped. Press `enter` (or `r`) to resume, or `n` to write a note for the agent first. Press `k` to recheck files you fixed by hand without running an agent (when the flow has a `check`, `outputs` or `must_edit`). Press `c` to reopen the agent's own conversation (Claude, Gemini, Copilot or Codex), or `esc` to leave it. `R` on the Flows tab brings the offer back later.

## 3. Run your first flow

Grab any meeting notes in Markdown, then either use the **Flows** tab, or type:

```bash
auto meeting_action_items --path notes.md
```

auto loads the flow's prompt and skill, hands them to your agent, and the agent adds a checklist of action items — with owners and due dates — to the end of `notes.md`.

Want to see exactly what would be sent first? Add `--dry-run`.

## 4. Make it yours

- **New flow:** open the **Create** tab, or run `auto create "what it should do"`. See [Creating flows](creating-flows.md).
- **Many files at once:** `auto polish_docs --path 'docs/**/*.md' --each --jobs 4`. See [Automation and CI](automation-and-ci.md).
- **Inside your agent:** `auto export --to claude` and use `/meeting_action_items notes.md` in Claude Code. See [Flows inside your agents](flows-inside-agents.md).
