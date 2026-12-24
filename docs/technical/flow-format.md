# Flow format

## Flow — `flows/<name>.json`

The file name is the flow's name (`auto <name>`).

```json
{
  "auto": "flow/1",
  "description": "Two passes over your docs: proofread, then tighten",
  "prompts": ["proofread", "tighten"],
  "skills": ["friendly-docs"],
  "files": ["docs/**/*.md", "README.md"],
  "mode": "sequential",
  "brand": "claude",
  "model": "opus",
  "autonomy": "edits",
  "workdir": ".",
  "extra_args": [],
  "retries": 1,
  "fallback": ["codex", "gemini"],
  "timeout": 600,
  "check": "npx markdownlint-cli2 \"$AUTO_TARGETS\"",
  "vars": {
    "out": { "required": true, "description": "deck path to write (.html)" },
    "theme": { "default": "dark", "description": "color theme" }
  },
  "allow_commands": ["python3 *check_slides.py *"],
  "tools": ["read", "edit", "shell"],
  "dirs": ["../logs"],
  "outputs": ["{{out}}"]
}
```

| Field | Default | Meaning |
|---|---|---|
| `auto` | none | The file header, `"flow/1"` (new in 0.3.0). It says what the file is: a KAT packet saved next to your flows carries `"kat/1"` and is never mistaken for a broken flow. Optional: a `.json` file in a flows folder without it is a flow, as before. A newer version (`"flow/2"`) is reported as made by a newer auto. `auto new`, `auto create` and the chain builder write it. |
| `description` | — | One line, shown in listings and exports. |
| `prompts` | *required* | Prompt names (files in `prompts/`), or inline text: `{"inline": "…"}`. |
| `skills` | `[]` | Skill names, loaded before the prompts. |
| `files` | `[]` | Default targets: paths, folders or globs. `--path` replaces them. |
| `mode` | `combined` | `combined`: all prompts in one agent run. `sequential`: one run per prompt, in order; stops at the first failure. |
| `brand` | config `default_brand` | Agent to use. |
| `model` | brand setting | Model passed to the agent. It is the model of the flow's own agent (`brand`, else the default agent): another agent, such as a fallback, a `--brand` override or one in `auto compare`, uses its own `brands.<id>.model` (or its default), and auto says so in `--dry-run`. `--model` likewise goes only to the main agent, never to a fallback. |
| `autonomy` | config `autonomy` | `plan` (read-only) · `edits` (may edit files) · `full` (may run any tool). Custom agents get no autonomy setting: they do what their command line allows, and auto warns under `plan`. A `plan` flow with `outputs` or `must_edit` is warned about too: it can't write them. |
| `workdir` | current folder | Folder the agent (and `check`) runs in. A relative path is relative to the **auto home** that defines the flow, so `"."` means "the repository root" for a repository that carries its own flows. Never the filesystem root, your home folder (or above it) or a credentials folder: the agent reaches everything in its work folder, so auto stops instead. That includes running a flow without `workdir` from your home folder: `cd` into a project folder first. A top-level folder such as `/app` or `/workspace` in a container is fine. |
| `extra_args` | `[]` | Extra arguments for the flow's own agent CLI (its `brand`, else the default agent), like `model`: a fallback agent, or another agent picked with `--brand`, doesn't get them, since its CLI would likely reject them (`--effort` sent to Gemini, say). Nor does a fallback agent get the arguments after `--`. Each agent always gets its own `brands.<id>.extra_args`. auto says so in the plan. |
| `retries` | `0` | Extra attempts per agent after a failure. |
| `retry` | `"resume"` | How a retry starts. `"resume"`: back in the failed attempt's conversation, told only what went wrong (Claude Code forks it; Gemini CLI, Copilot CLI and Codex continue it). It starts fresh anyway for a fallback agent, a custom agent, or when the agent's CLI crashed or timed out. `"fresh"`: a new conversation with the whole prompt every time. A multi-step `sequential` flow's retry with the same agent doesn't run the earlier steps again: it starts at the step that failed, or at the last step when every step succeeded and the check (an output, `must_edit`) failed, in that step's conversation (or fresh, as above); only that step is told what went wrong. A fallback agent starts at the first step. |
| `fallback` | `[]` | Agents to try next, in order. Each uses its own configured model, not the flow's `model`. An agent whose CLI refuses to start in the folder (Gemini CLI in a folder it doesn't trust) that can't be started at all (a broken install), or whose account reached a usage limit isn't retried: the next agent runs. |
| `timeout` | none | Seconds before an agent step is stopped. The `check` gets the same limit (and has none without it). |
| `check` | none | Shell command that must pass afterwards. `--check` on the command line (and a chain's final gate) runs in addition to it, never instead of it. It runs in the work folder, can use the same `{{placeholders}}` as prompts, and gets `AUTO_FLOW`, `AUTO_TARGETS` (newline-separated; past 64 KB it holds the first targets that fit, and `AUTO_TARGETS_FILE` names a file with all of them, in the attempt's private temporary folder), `AUTO_HOME` and every variable as `AUTO_VAR_<NAME>` (e.g. `AUTO_VAR_OUT`). A placeholder nothing fills is reported before the run (`--dry-run` shows it) and left as written, so a command's own braces, such as docker's `--format '{{.State}}'`, still work. Its output and error output are kept as one text, in the order they were written (a compiler's warnings stay before the test failures after them). The last 2,000 characters are kept, and a retry is told them. On Windows, a check whose `{{placeholders}}` would put a `%` in the command is not run (cmd.exe would expand it, even inside quotes): read such a value from the environment instead. When the output is longer, the retry is also told its size ("84 KB in 2,100 lines"), the first line that reports a failure before that end (a compiler's first error or the first failed test, matched by whole words such as `error`, `FAILED` or `panicked`, never a passing line like `test_error ... ok` or `Compiling thiserror`) with up to 10 lines after it, and where the whole output is: `.auto-logs/<flow>-<unit>.log` in the work folder, which the agent can search or read in parts. That folder has a `.gitignore` of `*`, so git, `must_edit`, a chain's handover and KAT never count it as the agent's work. Each log is removed before the unit's next check runs, so a check that searches the folder never finds its own earlier output; the last failed attempt's log stays, named under `log` in its check report (the folder goes once it is empty). A check may start another auto run (an independent reviewer, for example): see "Acceptance against the request" in [Chains: recipes](../guides/chains.md#recipes). |
| `vars` | `{}` | Variables the prompts use as `{{name}}`, in order. Each has `required`, `description`, `default` and `path` (or is just a description string). A value that is a path is made absolute (relative to where you ran auto) and its folder is made reachable for the agent, like `--path`. `"path": true` says a variable always holds a path; `"path": false` says it never does, whatever its value looks like (a git ref such as `origin/main`, a repo name such as `owner/repo`). Without either, auto takes a value for a path only with evidence: path syntax (`./a`, `../a`, `~/a`, `/a`), a file name (`out/deck.html`, `deck.html`), or a first folder that exists where you run auto. A `--var` value taken for a path that way is reported in a warning, with the `"path": false` that stops it. A `default` can use placeholders: the built-ins (`{{path}}`, `{{files}}`, `{{cwd}}`, `{{flow}}`, `{{skill_dir:…}}`) and other variables, e.g. `"out": {"default": "{{path}}.review.md"}` or `"cmd": {"default": "wc -l {{path}} > {{out}}"}`. In a [chain](../guides/chains.md), the chain's own variable defaults and a link's `vars` are filled in the same way, for each link. A value given with `--var` is used as written: a placeholder in it is not filled (auto warns), and a path that would keep one (a folder named `{{cwd}}`) stops the run. A default that uses `{{path}}` or `{{files}}` needs a target, like a prompt that does. A missing required variable stops the run with a clear message; `auto show` lists them, and the UI's Run wizard asks for each one in its Settings step. |
| `outputs` | `[]` | Files the flow must produce (`{{placeholders}}` allowed, relative to the work folder). After the agent finishes, each must exist and have been written during the run (any attempt of it, so a retry need not rewrite a good output); otherwise the attempt fails with "expected output was not produced" (and is retried or handed to the fallback). They're listed in the prompt under "Expected output". An output whose path would still have a `{{placeholder}}` in it stops the run before the agent starts. An output's missing parent folders are created just before the run (never with `--dry-run`), since not every agent's file tool can make one (Copilot CLI's can't). |
| `max_cost` | none | Spending cap in US dollars for a run (`--max-cost` overrides it); for a chain, the whole chain. Only Claude Code reports a cost: other agents' steps can't be counted, and auto warns. See [cost limits](../guides/chains.md#cost-limits). |
| `live_notes` | `true` | `false` refuses [live notes](../guides/live-notes.md) (`auto note`) for runs of this flow; in a chain flow, for the whole chain. Notes are allowed by default. With Claude Code, auto adds per-run hooks with `--settings` so notes reach the agent between tool calls (`--dry-run` shows them); a flow that passes its own `--settings` in `extra_args` gets notes only at natural pauses. |
| `chain` | `[]` | Makes this flow a [chain](../guides/chains.md): flows to run one after another instead of prompts. Links are flow names or `{"flow", "check", "vars", "brand", "model", "dirs", "kat", "session"}`. `"session": "continue"` makes a link's agent continue the previous link's conversation instead of starting a new one ([Continuing the conversation](../guides/chains.md#continuing-the-conversation)). |
| `kat` | off | In a chain, this flow hands the next link checked findings ([KAT](../guides/chains.md#findings-kat)): `true` (12 KB budget) or `{"max_bytes": N}`. The agent ends its reply with a ` ```kat ` block; auto checks every quote against its file before the next link sees it. A chain link's own `"kat"` wins over its flow's. |
| `must_edit` | `false` | The flow edits its targets in place. If the run finishes with every target file unchanged, it counts as failed ("no target file was changed (checked: …)", naming the targets) and is retried or handed to the fallback, so an agent that only explains why it couldn't do the work is never reported as "ok". Changes count from the unit's first attempt, so a retry that keeps an earlier attempt's edit and only fixes what the check complained about passes. In a chain, the targets are what the previous link handed over: its `outputs` if it declared any, so a fixer after an investigator that declared `outputs: ["findings.md"]` would be checked on `findings.md`; hand the folder over instead. For a folder target, its files are compared; in a git repository, files git ignores (build output, logs) and `.git` are left out, so running a build is not an edit. |
| `allow_commands` | `[]` | Extra shell commands the agent may run without asking, in glob style. auto maps them per agent, and warns (before the run, in `--dry-run` and in `auto show`) about each entry an agent can only allow more widely, or not at all. Claude Code: `--allowedTools "Bash(…)"`, the same glob style, matched as written. Copilot: `--allow-tool "shell(…)"`; Copilot names a command by its program as typed (`python3`, `./check.sh`), or, for `git`, `gh`, `glab`, `npm`, `npx`, `yarn`, `pnpm`, `cargo`, `go`, `composer`, `pip`, `pipenv`, `poetry`, `conda`, `mvn`, `gradle`, `gradlew`, `dotnet`, `bundle`, `swift`, `sbt`, `flutter`, `mix`, `cabal` and `stack`, by the program and the next word, and has no globs. So `git status*` becomes `shell(git status)` (`git push` stays refused), `git *` becomes `shell(git:*)`, and `npx vitest *` becomes `shell(npx vitest)`; `python -m pytest *` becomes `shell(python)`, which allows every `python` command, and `poetry run pytest *` becomes `shell(poetry run)` (both warned); an entry whose program is a pattern (`*check.sh *`) gets no rule, so the command is refused. Gemini: `--allowed-tools=run_shell_command(<start>)`, which allows every command that starts that way: the entry's words up to its first pattern (`git status*` → `git status`, `auto handover next*` → `auto handover next`; `git -C * log *` → `git -C`, warned); Gemini splits its rules at commas, so an entry whose start has one (`sed -n 1,5p *`) gets no rule, so the command is refused (warned). Codex doesn't read `allow_commands`: under `edits` its sandbox lets the agent run any command (writing only to its folders), and auto warns. Custom agents get none either, and auto warns. Use this instead of jumping to `"autonomy": "full"`. Under `plan` they are not given to the agent (auto warns): an allowed command could change files, and `plan` is read-only. Under `edits`, a command that isn't listed is refused, because a headless run has nobody to approve it. When output is captured (`--json`, `--report`, `--markdown`, `--each`, `--jobs`, `--max-cost`), auto warns about each refused call and lists it under `denied` in the step's report (Claude Code). A command joined with `&&`, `;` or `|` is allowed only when every part is: read-only commands such as `grep` or `wc` pass on their own, and each other part needs its own entry. The warning for a refused call names the narrowest entries to add: a tool keeps its subcommand (`git -C * log *`, `gh run list *`, never a bare `git *` that would also allow `git push`), shell keywords such as `for` or `cd` are skipped, and an entry that can change or delete things is pointed out. Under `edits`, the prompt tells Claude Code, Copilot and Gemini agents which commands they may run, so they don't spend calls on refusals. |
| `tools` | all | The only tools the agent loads: least privilege. Any of `read` (read and search files), `edit` (create and change files), `shell` (run commands; which ones is still up to `autonomy` and `allow_commands`), `web` (fetch pages, search), `agents` (start subagents), `skills` (the agent CLI's own installed skills and commands; a flow's `skills` reach the agent either way) and `mcp` (the agent CLI's configured MCP servers). `[]` loads none. Left out, the agent loads everything it has. Set it on every flow: a tool the agent doesn't load is one it can't misuse, and every loaded tool is described in its context on every turn. Claude Code starts at about 22k tokens of context with everything loaded, and at about 9k with `["read", "edit", "shell"]`, and every benchmark gives each way of working only read, edit and shell. Claude Code gets `--tools` with its own names (`read` → `Read,Glob,Grep`, `edit` → `Edit,Write,NotebookEdit`, `shell` → `Bash,PowerShell`, `web` → `WebFetch,WebSearch`, `agents` → `Agent`, `skills` → `Skill`), plus `--strict-mcp-config` without `mcp` (a server you pass with `-- --mcp-config …` still loads) and `--disable-slash-commands` without `skills`. Other agents have no such setting: they load their full tool set, and auto warns. auto also warns when the list leaves out what the flow needs: `shell` for `allow_commands`, `edit` for `outputs` or `must_edit`. In a chain, each link uses its own flow's `tools`. |
| `dirs` | `[]` | Extra folders the agent may use besides its work folder, such as log folders or a shared data folder. Also accepted as `add_dirs` or `include_directories`. Each agent gets its own flag for them (Claude Code, Codex and Copilot `--add-dir`, Gemini `--include-directories=`), so one flow works with every agent. `{{placeholders}}` are allowed, and a relative path is relative to the work folder. The agent can read these folders and, under `edits` or `full`, change files in them too. A folder that doesn't exist is left out with a warning. A folder that is never safe to share stops the run (see **Folder access**). `--dir` on the command line adds more. An entry `{"path": "../data", "read_only": true}` is a folder the agent may read but must not change (see **Read-only folders**); `--read-dir` adds one for a run. |

**Folder access.** An agent can only reach its work folder. For a target, an output or a `--var` path outside it, auto shares **that path's own folder**, and says so in a warning:

- A new output folder is created just before the run (never with `--dry-run`).
- A `--var` path whose folder doesn't exist is not shared.
- The filesystem root, top-level folders (`/etc`, `/Users`) and your home folder (or anything above it) are never shared, so a typo in a path can't open up the whole disk. The same goes for the work folder itself: a flow that would run in one of them (or in a credentials folder) stops.
- Credential folders are never shared either: `~/.ssh`, `~/.gnupg`, `~/.aws`, `~/.azure`, `~/.kube`, `~/.docker`, `~/.password-store`, `~/.config/gcloud`, `~/.config/gh`, `~/.config/op`, `~/.cargo`, `~/.local/share/keyrings` and `~/Library/Keychains`; the agent CLIs' own logins and settings (`~/.claude`, `~/.claude.json`, `~/.codex`, `~/.gemini`, `~/.copilot`, `~/.config/github-copilot`), where an agent could read a login or add a hook that runs in every later session; nor `~/.netrc` or `~/.git-credentials`; nor any folder that contains one (such as `~/.config` or `~/.local`). Symlinks are followed before checking.
- For a target, output or variable, auto warns and leaves such a folder out. For a folder you named in `dirs` or `--dir`, the run stops instead, because it was asked for explicitly. If you really mean it, pass the agent's own flag yourself after `--` (e.g. `-- --add-dir <dir>`).
- Gemini takes its folders as one comma-separated list, so a folder whose name contains a comma isn't given to Gemini (auto warns).
- A flow's `dirs` give its agent access to those folders. Before running a flow you didn't write, check it with `auto show <flow>`, which lists its folders, and look at its `autonomy` and `extra_args` too.

**Read-only folders.** A `dirs` entry `{"path": "…", "read_only": true}` (or `--read-dir` for one run) is a folder the agent may read but must not change. The prompt always says so, under "Read-only folders". auto also enforces it as far as each agent's CLI allows, and never claims more:

| Agent | Read-only folder |
|---|---|
| Claude Code | Enforced: the folder is added with `--add-dir`, plus a `--disallowedTools "Edit(//<folder>/**)"` rule (and a second one for its real path when that differs from the path written: a symlink, or `/tmp` → `/private/tmp` on macOS). Claude Code then refuses every file edit there (and shell output redirected into it with `>` or `tee`) in every permission mode. Commands a flow allows in `allow_commands` aren't checked against the folder (an allowed `git -C *` could still reset it), and under `full` autonomy no shell command is, so auto warns before the run, checks the folder itself after each step (see below), and `--dry-run` says *file edits blocked; allowed commands aren't, so auto checks it after the step*. Under `full` autonomy the folder counts as not enforced. Keep `allow_commands` to read-only commands when a flow has read-only folders. A folder whose name has `*`, `?`, `[`, `]` or `!` can't be named in a rule (Claude Code would read it as a pattern): it gets no rule, is reported *not enforced*, and is checked after each step. |
| Codex | Enforced by Codex's sandbox: Codex may read any folder, so a read-only one is simply not given to `--add-dir`. Not enforced under `full` autonomy (no sandbox), or when the folder is inside the work folder, another writable folder or the temp folder; auto warns then, and checks the folder after each step. A folder in your own Codex config's `writable_roots` stays writable. |
| Gemini CLI, Copilot CLI | Not enforced: a folder they can read, they can change. auto warns at run time and in `--dry-run`, and checks the folder after each step. Under `plan` autonomy they change nothing anywhere. |
| Custom agents | Not enforced; auto warns and checks the folder after each step. |

**Checked after the step.** A read-only folder the agent's CLI doesn't enforce (and, when the flow allows commands, every read-only folder of a Claude Code run) is recorded before the unit's first attempt: every file in it, git-ignored ones included (only `.git`, which `git status` rewrites, and the caches running code or tests write, `__pycache__`, `.pytest_cache`, `.mypy_cache` and `.ruff_cache`, are left out), by size and modification time, so nothing is read. After each attempt's steps auto looks again. If anything was added, removed or written there, the attempt fails with `read-only folder changed: <folder> (<n> files: a, b, c +k more) — <agent> can't keep it read-only, so auto checked it after the step`, the changed files are listed under `read_only_changed` in the attempt's report (at most 200), and there is no retry and no fallback agent: another try can't undo the change, so restore the folder yourself. Each unit compares the folder with how it was when that unit started, so with `--jobs` the change may be another unit's that ran at the same time: the error says so. A writable folder (`dirs`) or an output inside a read-only folder may be written. An attempt that fails for another reason passes the folder on as it is then, so what its `check` wrote there isn't blamed on the next attempt. Skill folders are given read-only as far as the CLI allows, but not checked after the step. A folder with more than 20,000 files is checked by its first 20,000 (in path order), and auto says so. Folders the CLI enforces are never walked.

A read-only folder that contradicts the flow stops the run before anything is paid for: one that contains the work folder, a declared output, or a target of a `must_edit` flow. A folder named both ways stays read-only. `--dry-run` marks each read-only folder *enforced* or *not enforced by <agent>; auto checks it after the step*.

Command-line options always override the flow's values.

A key auto doesn't know (a typo such as `"tool"` or `"max_costs"`) doesn't stop the flow from loading, but it is never ignored silently: `auto show`, `--dry-run` and every run warn about it and name the nearest known key.

## Prompt — `prompts/<name>.md` (or `.txt`, `.prompt`)

```markdown
---
description: One line shown in listings
---
Proofread {{path}}. Fix spelling and grammar only; keep the meaning.
```

| Placeholder | Value |
|---|---|
| `{{path}}` | first target |
| `{{files}}` | all targets, as a bullet list |
| `{{cwd}}` | the work folder |
| `{{flow}}` | the flow name |
| `{{key}}` | value from `--var key=value` (declare it in `vars` to make it required, give it a default, and get it listed everywhere) |
| `{{skill_dir:<name>}}` | the folder of a skill the flow uses, e.g. `{{skill_dir:deck-style}}/check.py`; also works in `check`, and inside skill text (the only placeholder there), so a skill can name its own helper scripts |

If a prompt never mentions its targets, auto appends a "Target files" section. Every prompt also ends with one line telling the agent how to fail honestly: if it couldn't do the task, it ends its reply with `AUTO_FAILED: <reason>`, and auto reports that step as failed with the reason, instead of "ok".

When a target or a declared output lies outside the folder the agent runs in, auto warns and grants the agent access to that folder (`--add-dir` or the equivalent), so the write doesn't silently fail. A placeholder nobody fills (a typo, or a `--var` you forgot) is reported as a warning before the agent starts. If a prompt, an output, a `dirs` entry, the `check` or a variable default uses `{{path}}`/`{{files}}` and no target was given, auto stops with a clear message instead of running with an empty path.

## Skill — `skills/<name>/SKILL.md` or `skills/<name>.md`

```markdown
---
name: friendly-docs
description: Voice and formatting for friendly, skimmable docs
---
# Friendly docs
- Talk to the reader as "you"; keep sentences short.
```

Folder skills may carry extra files (templates, examples); the agent may read the folder but not change it. Claude Code is refused file edits there (as for a read-only folder), Codex reads it without getting write access, and other agents are told. This is the same layout Claude Code, Copilot, Gemini and Codex use, so skills can be shared both ways.
