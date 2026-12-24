# Configuration

## Where auto keeps things

auto looks for its **home** in this order:

1. `--home <DIR>`
2. `$AUTO_HOME`
3. the nearest parent of the current folder that contains `auto.config.json` (a repository can carry its own flows)
4. the same, next to the auto executable (a source checkout)
5. your personal folder:
   - **macOS / Linux:** `~/.auto`. The first time you open `auto ui`, auto asks before creating it (with three starter flows). Other commands create it on first use without asking, since a script has no one to answer.
   - **Windows:** the first time you open `auto ui`, you choose: create a personal folder (`%USERPROFILE%\.auto` is suggested; type any path), or keep using the repository / current folder. The choice is remembered in `%APPDATA%\auto\home.txt`; delete that file to be asked again. Commands never create a folder on Windows. A `%USERPROFILE%\.auto` from an earlier version is still used.
6. otherwise, the current folder

**Homes are layered.** Inside a repository with its own home, auto searches the repository's folders first, then your personal `~/.auto` folders, so your own flows stay available. When two folders define the same name, the first one wins. To turn this off for a repository:

- **Command:** `auto config set include_user_home off` (run inside the repository; `on` or `auto config unset include_user_home` turns it back on).
- **UI:** `auto ui` → Settings → General → **Include ~/.auto**, then `s` to save. The Directories panel shows whether `~/.auto` is currently searched.
- **File:** `"include_user_home": false` in the repository's `auto.config.json`.

## `auto.config.json`

Every field is optional; missing fields use the defaults below. Edit it in the UI (**Settings**), with `auto config set`, or by hand. A key auto doesn't know (at the top level or in `brands.<id>`) is ignored, and every command warns about it with the nearest known key (`"default_brnad" (did you mean "default_brand"?)`).

```json
{
  "flows_dirs": ["flows", "~/team/auto-flows"],
  "prompts_dirs": ["prompts"],
  "skills_dirs": ["skills"],
  "default_brand": "claude",
  "autonomy": "edits",
  "mouse": true,
  "brands": {
    "claude": { "model": "opus", "extra_args": ["--effort", "high"] },
    "codex": { "binary": "/opt/codex/bin/codex" }
  },
  "custom_brands": [
    { "id": "aider", "binary": "aider", "args": ["--yes-always", "--message", "{full_prompt}"] }
  ]
}
```

| Key | Default | Meaning |
|---|---|---|
| `flows_dirs`, `prompts_dirs`, `skills_dirs` | `["flows"]`, `["prompts"]`, `["skills"]` | Folders searched in order; the first folder wins when two define the same name. Relative paths start at the auto home; `~` works. A single string is accepted too. |
| `default_brand` | `claude` | Agent used when a flow or command doesn't name one. |
| `autonomy` | `edits` | `plan`, `edits` or `full`. |
| `mouse` | `true` | Mouse control in the UI (turn off to select text with the mouse). |
| `include_user_home` | `true` | Also search `~/.auto`'s folders when this home isn't `~/.auto`. |
| `brands.<id>.binary` | the brand's default | Executable name or path. |
| `brands.<id>.model` | CLI default | Model passed to the CLI. |
| `brands.<id>.extra_args` | `[]` | Appended to every invocation. |
| `custom_brands` | `[]` | Template-driven agents — see [Adding an agent](../architecture/adding-an-agent.md). |

## `auto config`

```bash
auto config keys                                  # every key with its value
auto config set default_brand gemini
auto config set flows_dirs "flows; ~/team/flows"  # lists use ';'
auto config unset brands.claude.model             # back to default
auto config reset                                 # everything back to default
```

A broken `auto.config.json` never locks you out: auto reports it and `auto config reset` (or the UI) repairs it.
