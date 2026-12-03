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
| **Flows** | Pick a flow, press `enter`, choose files in the browser, run. In the run dialog, `ctrl+b` picks the agent, `ctrl+e` runs once per file and `ctrl+j` sets how many run at a time; `ctrl+v` sets variables, `ctrl+a` the autonomy, `ctrl+l` a cost cap and `ctrl+t` a tag, and `ctrl+d` is a dry run. Press `p` to see the exact prompt (every link of a chain) and `x` to export a flow into your agents. A flow file with a mistake is listed in red with the reason; press `e` to fix it. The details show how the flow's last run went; if it failed, press `R` to continue it (see below). |
| **Create** | Describe a new flow in plain words; your agent drafts it; you approve. |
| **Prompts** / **Skills** | Read what each flow sends to the agent. |
| **Brands** | See which agent CLIs you have and pick your default. |
| **Settings** | Choose folders, defaults, and anything else. |

Everything works with the mouse as well as the keyboard. Press `?` for all keys. When a run finishes, press enter to come back to the UI.

If that run failed or was interrupted, the UI offers to continue it (the same as `auto resume`): the parts that worked are kept and only the failed ones run again, each told why it failed. Press `enter` (or `r`) to resume, `n` to add an instruction for the agent first, `k` to recheck files you fixed by hand without running an agent (when the flow has a `check`, `outputs` or `must_edit`), `c` to reopen each failed part's own agent conversation (Claude, Gemini, Copilot or Codex), or `esc` to leave it. `R` on the Flows tab brings the offer back later.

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
