<p align="center">
  <img src="assets/logo-wordmark.svg" alt="auto — one command · any agent" width="560">
</p>

<p align="center">
  <b>One command. Any agent. Your conventions, every time.</b>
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
  <a href="#install">Install</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#the-ui">The UI</a> ·
  <a href="#works-with-any-agent">Any agent</a>
</p>

---

**auto** turns the things you keep asking your AI agent to do into named, repeatable commands.

You describe each job once, as a small JSON **flow**: which **prompt(s)** to send, which **skills** to load and which **files** to work on. After that, one line runs it with Claude Code, GitHub Copilot CLI, Gemini CLI, Codex or any other agent CLI you have:

```bash
auto shape_slide --path decks/q3/intro.md
```

auto then:

1. loads the flow `shape_slide.json`,
2. loads the `slide-conventions` skill,
3. fills in the `shape_slide` prompt with your file,
4. runs your agent headlessly.

You don't copy and paste prompts or explain the house rules again. auto is free and open source under the [MIT License](LICENSE).

## Install

Get the installer for your computer from the [**latest release**](../../releases/latest):

| Your computer | Download |
| --- | --- |
| Mac with Apple Silicon (M1 and later) | `auto_x.y.z_aarch64.dmg` |
| Mac with an Intel chip | `auto_x.y.z_x64.dmg` |
| Windows | `auto_x.y.z_x64-setup.exe` |
| Debian or Ubuntu | `auto_x.y.z_amd64.deb` (or `_arm64.deb`) — `sudo apt install ./auto_x.y.z_amd64.deb` |

- **Mac:** open the `.dmg` and drag **auto** into Applications. The first time you open it, macOS may warn that it comes from an unidentified developer: right-click → **Open** → **Open**. The app opens auto's UI in Terminal and offers to install the `auto` command for every terminal.
- **Windows:** run the setup. It installs for your user only (no admin rights needed), puts `auto` on your PATH and adds **auto** to the Start menu.
- **Linux:** the `.deb` installs `auto` into `/usr/bin`.

Prefer a single command?

```bash
# macOS / Linux
curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh
```

```powershell
# Windows (PowerShell)
irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex
```

When an installed copy runs for the first time, it creates **`~/.auto`** with starter flows, prompts and skills. That folder is yours: edit it, or add more folders in Settings.

You'll also need at least one agent CLI. Run `auto --scan` to see which ones you have.

## Quick start

```bash
auto --scan                                   # which agent CLIs do you have?
auto list                                     # what can you run?
auto shape_slide --path my-slide.md --dry-run # see exactly what would be sent
auto shape_slide --path my-slide.md           # do it
auto ui                                       # browse, run and configure
```

## How it fits together

```
~/.auto/                  (or any folder with an auto.config.json)
├── auto.config.json      ← settings (safe to delete: defaults apply)
├── flows/                ← what to run        shape_slide.json
├── prompts/              ← what to ask        shape_slide.md
└── skills/               ← how to do it well  slide-conventions/SKILL.md
```

Flows, prompts and skills can each come from **several folders**. For example, use your personal folder and also a team folder synced through git. auto searches the folders in order, and when two folders define the same name, the first one wins.

### Flows

A flow is a JSON file. Its file name is its command name.

```json
{
  "description": "Shape a slide to the house conventions",
  "prompts": ["shape_slide"],
  "skills": ["slide-conventions"],
  "files": ["decks/**/*.md"]
}
```

| Field         | What it does |
|---------------|--------------|
| `description` | Shown in `auto list` and the UI. |
| `prompts`     | Prompt names, or inline text as `{"inline": "…"}`. They run in order. |
| `skills`      | Skill names, loaded before the prompts. |
| `files`       | Default targets: paths, folders or globs. `--path` replaces them. |
| `mode`        | `combined` (default) sends all prompts in one run. `sequential` runs them one by one and stops on the first failure. |
| `brand`       | Pin an agent for this flow: `claude`, `copilot`, `gemini`, `codex` or a custom one. |
| `model`       | Pin a model. |
| `autonomy`    | `plan` (read-only), `edits` (may edit files) or `full` (may run any tool). |
| `workdir`     | Folder the agent runs in (defaults to where you ran auto). |
| `extra_args`  | Extra flags for the agent CLI. |

### Prompts

A prompt is a Markdown or text file. Front-matter is optional, and `{{placeholders}}` are filled in for you:

```markdown
---
description: Restructure a slide so it follows the slide conventions
---
Reshape the slide at {{path}} so it follows the loaded slide conventions.
```

| Placeholder | Value |
|-------------|-------|
| `{{path}}`  | the first target file |
| `{{files}}` | every target file, as a bullet list |
| `{{cwd}}`   | the working directory |
| `{{flow}}`  | the flow name |
| `{{key}}`   | anything you pass with `--var key=value` |

If a prompt uses `{{path}}` but you didn't give a target, auto tells you instead of sending a half-filled prompt. If a prompt never mentions its files, auto adds a "Target files" section for you.

### Skills

A skill is either a folder (`skills/<name>/SKILL.md`, plus any resources next to it) or a single file (`skills/<name>.md`). That's the same layout Claude Code uses, so you can reuse existing skills as they are.

## Commands

| Command | What it does |
|---------|--------------|
| `auto <flow> [--path P]…` | Run a flow |
| `auto list [flows\|prompts\|skills]` | List everything (also `auto --list`) |
| `auto show <flow>` | Show a flow's details and check its references |
| `auto --scan` / `auto scan --apply` | Find installed agent CLIs; `--apply` saves the results |
| `auto ui` | The interactive UI (also `auto --ui`) |
| `auto config [show\|keys\|get\|set\|unset\|reset\|path]` | View or change settings |
| `auto init` | Write the starter flows into your first folders |
| `auto run <flow> …` | Run a flow whose name clashes with a built-in command |

These options work with every flow:

| Option | Meaning |
|--------|---------|
| `-p, --path <PATH>` | Target file, folder or glob. Repeat it for several targets. |
| `-b, --brand <BRAND>` | Use a different agent this time |
| `-m, --model <MODEL>` | Use a different model this time |
| `--autonomy <LEVEL>` | `plan`, `edits` or `full` |
| `-n, --note <TEXT>` | An extra instruction added to the prompt |
| `--var key=value` | Fill a `{{key}}` placeholder |
| `--dry-run` | Print the composed prompt and command, then stop |
| `--home <DIR>` | Use a different auto home |
| `-- <args>` | Pass the remaining arguments straight to the agent CLI |

## The UI

`auto ui` is a full-screen terminal app with five tabs. You can drive it with the **keyboard or the mouse**: click a tab, click a row to select it and click it again to open it, scroll with the wheel, and click the key hints in the status bar.

- **Flows** shows each flow's prompts, skills and targets. Press `p` to preview the exact composed prompt. Press `enter` (or click) to run the flow. That opens a **file browser** where you pick targets:
  - mark files with `space`, a click or a right-click;
  - open folders with `enter`;
  - type to filter, or type a path to jump to it;
  - press `tab` to show hidden files.

  Then choose **Run** or **Dry run**.
- **Prompts** and **Skills** let you read each file and see which flows use it. Press `e` to open it in your editor.
- **Brands** shows the live scan of installed agent CLIs. Press `enter` to make one the default, or `r` to scan again.
- **Settings** opens with the **Directories** panel: the folders auto searches for flows, prompts and skills, each with a ✓ (or ✗ if missing) and an item count. Open one to **add folders through a folder picker**, remove them, or reorder them. Below that you can edit everything else in place:
  - `enter`, `space` or a click cycles choices, and `enter` edits text (`←/→` switch tabs, as everywhere);
  - `d` restores one setting, `R` resets all settings to the defaults, and `s` saves.

  The **Mouse** setting turns mouse control off if you'd rather select text the usual way.

Switch tabs with `←/→`, `tab` or `1`–`5`. Press `?` at any time to see every key.

## Settings

Settings live in `auto.config.json`. Every field has a default, so the file only needs the parts you change:

```json
{
  "flows_dirs": ["flows", "~/team/auto-flows"],
  "default_brand": "claude",
  "brands": { "claude": { "model": "opus" } }
}
```

```bash
auto config set default_brand gemini
auto config set flows_dirs "flows; ~/team/auto-flows"   # folders separated by ;
auto config set brands.claude.model opus
auto config unset brands.claude.model                   # back to default
auto config reset                                       # everything back to default
```

If the file gets corrupted, auto says so, and `auto config reset` still works to repair it.

## Works with any agent

Built-in adapters cover **Claude Code**, **GitHub Copilot CLI**, **Gemini CLI** and **OpenAI Codex CLI**:

- **The prompt goes in on stdin.** It never travels as a command-line argument, so long, multi-line prompts work everywhere, including npm-installed CLIs on Windows.
- **Claude Code** gets your skills as an extra system prompt.
- **Copilot, Gemini and Codex** get your skills at the top of the prompt.

To add any other agent CLI, describe its command line in `custom_brands`:

```json
{
  "custom_brands": [
    { "id": "aider", "binary": "aider",
      "args": ["--yes-always", "--model", "{model}", "--message", "{full_prompt}"] }
  ]
}
```

| Placeholder | Value |
|-------------|-------|
| `{prompt}` | the task prompt |
| `{system}` | the loaded skills |
| `{full_prompt}` | skills + prompt in one message |
| `{model}` | the model (dropped along with its flag when unset) |

If you use no prompt placeholder at all, auto sends the full prompt on stdin. Custom brands show up in `--scan`, the UI and `--brand` straight away.

## For contributors

```bash
git clone https://github.com/leondavi/auto && cd auto
./auto list            # the launcher builds on first use and uses this repo as the home
cargo test
```

The code is in `src_rust/`. A shared backbone handles everything that doesn't depend on the agent, and each agent has its own small adapter folder:

```
src_rust/
├── main.rs        entry point and dispatch
├── cli.rs         argument parsing (flows are "external" subcommands)
├── config.rs      auto.config.json, folder lists, home discovery
├── settings.rs    setting keys shared by `auto config` and the UI
├── scaffold.rs    starter content and first-run setup of ~/.auto
├── catalog/       discovery of flows, prompts and skills across folders
├── compose.rs     flow + options → brand-neutral AgentRequest
├── runner.rs      dry-run and execution (prompt on stdin)
├── scan.rs        detection of installed CLIs
├── commands.rs    list / show / scan / config / init
├── term.rs        styled terminal output
├── ui/            terminal UI: app, render, panes, dialogs, browser, dirs, mouse, theme
└── brands/
    ├── mod.rs     the Brand trait and registry
    ├── claude/    Claude Code adapter
    ├── copilot/   GitHub Copilot CLI adapter
    ├── gemini/    Gemini CLI adapter
    ├── codex/     Codex CLI adapter
    └── custom/    template-driven adapter for any other CLI
```

To add a built-in agent:

1. Create `brands/<name>/mod.rs` that implements `Brand::build`.
2. Register it in `brands::registry`.

Nothing else needs to change.

### Building the installers

| Command | Produces (in `dist/`) |
|---------|-----------------------|
| `./scripts/build.sh` on macOS | `auto_<v>_<arch>.dmg` + `auto-<target>.tar.gz` (`--universal` for one Apple Silicon + Intel image) |
| `./scripts/build.sh` on Linux | `auto_<v>_<arch>.deb` + `auto-<target>.tar.gz` |
| `.\scripts\build.ps1` on Windows | `auto_<v>_x64-setup.exe` + `auto-x86_64-pc-windows-msvc.zip` (needs [NSIS](https://nsis.sourceforge.io)) |
| `./scripts/make_logo.py` | regenerates the logo SVGs (the wheel artwork is generated, not hand-drawn) |
| `./scripts/make_icons.sh` | regenerates `assets/icons/` from `assets/logo.svg` |

To release, bump `version` in `Cargo.toml`, then run `git tag vX.Y.Z && git push origin vX.Y.Z`. The [release workflow](.github/workflows/release.yml) builds every installer on macOS, Windows and Linux. It puts them in a draft release with `SHA256SUMS`, ready for you to review and publish.

## License

[MIT](LICENSE): free and open source. Use it, change it, share it.

---

<p align="center"><sub>Made for people who'd rather type one command than paste one prompt.</sub></p>
