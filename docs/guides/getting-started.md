# Getting started

This takes about five minutes. You need one agent CLI installed — Claude Code, GitHub Copilot CLI, Gemini CLI or Codex — and signed in.

## 1. Install auto

Download the installer for your computer from the [latest release](https://github.com/leondavi/auto/releases/latest):

| Your computer | File |
|---|---|
| Mac (Apple Silicon) | `auto_x.y.z_aarch64.dmg` |
| Mac (Intel) | `auto_x.y.z_x64.dmg` |
| Windows | `auto_x.y.z_x64-setup.exe` |
| Debian / Ubuntu | `auto_x.y.z_amd64.deb` |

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
| **Flows** | Pick a flow and press `enter` to open its run dialog (see below). Press `p` to see the exact prompt (every link of a chain) and `x` to export a flow into your agents. A flow file with a mistake is listed in red with the reason; press `e` to fix it. The details show how the flow's last run went; if it failed, press `R` to continue it (see below). |
| **Create** | Describe a new flow in plain words; your agent drafts it; you approve. |
| **Prompts** / **Skills** | Read what each flow sends to the agent. |
| **Brands** | See which agent CLIs you have and pick your default. |
| **Settings** | Choose folders, defaults, and anything else. |

Everything works with the mouse as well as the keyboard. Press `?` for all keys.

**Running a flow.** The run dialog lists the folder you opened the UI in:

- **Choose what it works on.** `space` marks a file or folder (`enter` opens a folder). To work on the folder you are looking at, press `.` or choose **this folder** at the top of the list. What you marked shows under **Targets**. A flow with its own `files` uses them when you mark nothing.
- **Run it.** Press `tab`, or `↓` past the last file, to reach the buttons. `←`/`→` choose one and `enter` presses it. `ctrl+r` runs and `ctrl+d` is a dry run (it shows what would be sent and runs nothing).
- **If it can't run yet,** the dialog says why above the buttons and names the key that fixes it: a target to mark, a variable to set with `ctrl+v`, or an agent to pick with `ctrl+b`. The **Run** button stays dimmed until then, and the UI stays open.
- **Options.** `ctrl+n` writes a note for the agent, which is added to every prompt (the same as `--note`). `ctrl+b` picks the agent, `ctrl+e` runs once per file, and `ctrl+j` sets how many run at a time. `ctrl+v` sets variables, `ctrl+a` the autonomy, `ctrl+l` a cost cap, and `ctrl+t` a tag. `ctrl+o` shows hidden files.
- **Notes.** The note box wraps and shows every line. `enter` keeps the note, `esc` goes back, and `alt+enter` or `ctrl+j` starts a new line. Pasted text goes in as it is, with all its lines.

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
