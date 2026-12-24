# Safety and permissions

auto starts an agent that can read, edit and run things without anyone watching. This page covers what that agent can reach, what it may do, what it costs, and where auto's protections end.

The short version: give every flow the least it needs, preview with `--dry-run`, and cap the spend with `--max-cost`.

## Preview before anything runs

```bash
auto <flow> --path notes.md --dry-run          # the exact prompt, agent command, folders and checks
auto <flow> --path notes.md --dry-run --json   # the same, as data
```

A dry run starts no agent and costs nothing. It also lists warnings, such as a read-only folder an agent can't enforce, a `tools` list that leaves out something the flow needs, a misspelt key in the flow file, or a `{{placeholder}}` in a check that nothing fills.

## Folders: only what the job needs

An agent can reach:

- its work folder;
- the folders of the files you point it at (`--path`);
- the folders the flow lists in `dirs`, or that you add with `--dir`.

auto never gives an agent the filesystem root, a top-level folder, your home folder, or credential folders such as `~/.ssh`, `~/.aws` and the agent CLIs' own login and settings folders (`~/.claude`, `~/.codex`, `~/.gemini`, `~/.copilot`), even if a flow asks for one. The work folder is never the filesystem root, your home folder (or above it) or a credentials folder: a flow whose `workdir` is one of them, or one run from your home folder without a `workdir`, stops before anything starts. `cd` into a project folder first. (A top-level work folder such as `/app` in a container is fine.)

**Skill folders are read-only.** A skill's folder (its instructions and helper files) may be read but not changed: Claude Code is refused file edits there, and Codex gets no write access to it. Gemini and Copilot are told. A skill's folder isn't checked after the step: its own scripts may write caches there. A skill the work folder is in, or one inside the work folder, is left as part of the project.

**Read-only folders.** `{"path": "../data", "read_only": true}` in `dirs` (or `--read-dir ../data`) gives a folder the agent may read but not change. Claude Code blocks file edits there, and Codex's sandbox keeps it read-only. Gemini and Copilot have no such setting: the agent is told, auto warns, and auto checks the folder after each step. If the agent changed anything there, the step fails, with no retry (see [flow format](../technical/flow-format.md)).

## Tools: only what the job needs

`tools` lists the only tools a flow's agent loads:

| Name | What the agent gets |
|---|---|
| `read` | read files, and search them (with Claude Code: `Read`, `Glob`, `Grep`) |
| `edit` | change and create files |
| `shell` | run commands (still limited by `allow_commands`, below) |
| `web` | fetch pages and search the web |
| `agents` | start subagents |
| `skills` | the agent CLI's own installed skills (the flow's `skills` arrive either way) |
| `mcp` | the agent CLI's MCP servers |

```json
{ "tools": ["read", "edit"] }
```

A review needs `["read"]`, and a flow that edits files `["read", "edit"]`. Add `shell` only when the prompt or `allow_commands` runs commands.

Narrow tools are also cheaper: every tool's description is in the agent's context on every turn. With Claude Code, `["read", "edit"]` starts each turn at about 9k tokens instead of 22k.

- **Without `tools`**, the agent loads everything it has: every tool, installed skill and MCP server. `auto show <flow>` then says *tools: all*.
- **auto warns** when the list leaves out something the flow needs: `shell` when `allow_commands` is set, or `edit` when the flow writes `outputs` or uses `must_edit`.
- **Only Claude Code can be narrowed** today. Other agents load their full tool set, and auto says so.

## Commands: headless means refused unless allowed

Nobody is there to approve a command in a headless run. With the default autonomy (`edits`), auto allows only the commands the flow lists in `allow_commands`, and refuses the rest:

```json
{ "tools": ["read", "edit", "shell"], "allow_commands": ["python -m pytest *"] }
```

- **The agent is told up front** which commands it may run, and to use its file tools to read and search instead of `cat`, `grep` or `find`.
- **Keep entries narrow.** `git -C * log *`, not `git *`, which would also allow `git push`.
- **Joined commands** with `&&`, `;` or `|` need every part allowed. So do `$(…)`, variables and loops. Redirects outside the allowed folders are refused, `/tmp` included.
- **Refused calls are reported** as `denied` in the JSON report. When a run was refused a command, auto suggests the narrowest `allow_commands` entry that would allow it.
- **Each agent matches entries its own way.** Claude Code matches them as written. Copilot CLI and Gemini CLI match only a command's start, so some entries allow more than they say (Copilot: `python -m pytest *` allows every `python` command; Gemini: `git -C * log *` allows every `git -C` command), and an entry that starts with a pattern (`*check.sh`) allows nothing. Codex doesn't read `allow_commands` at all: under `edits` its sandbox lets the agent run any command, writing only to its folders. auto warns about each of these before the run, in `--dry-run` and in `auto show <flow>`.

| Autonomy | What the agent may do |
|---|---|
| `plan` | read only |
| `edits` (the default) | read and edit within its folders; run only `allow_commands` |
| `full` | anything its tools allow. Avoid it outside a sandbox. |

## Limits you set

- `--max-cost 2.00` (or `"max_cost"` in the flow) caps what a run may spend. auto checks it before each step. In a terminal it asks whether to raise the cap; without one, it stops. **Only Claude Code's steps are counted**: it is the only agent CLI that reports a cost (Gemini and Codex report tokens only; Copilot and custom agents nothing). Other agents' steps run uncapped, and auto says so before the run.
- `--timeout 600` (or `"timeout"`) stops a stuck agent step. A check gets the same limit; without `--timeout`, neither has one.
- **Nothing an agent starts outlives it** (macOS and Linux, captured runs: `--json`, `--each`, `-j`, a cost cap, a timer): when the agent's CLI exits, whatever it left running in the background (a dev server, a watcher) is stopped, and so is everything it started when auto is interrupted, killed or loses its terminal. A timer or dashboard the agent starts on purpose is its own session and keeps going.
- **Timers are bounded and approved.** A [timer](timers.md) always has a count (default 1, at most 100), a lifetime (at most 24h) and one `--max-cost` for all its runs, and it stops after failed runs in a row. A person approves it (in a terminal, or `--yes` after the preview). Its flow is locked: if the flow, its prompts or the config change, it ends. It never survives a restart, and flushing all timers needs a person at a terminal or in `auto ui`.
- **Nesting is limited.** An agent that runs auto again is one level deeper, and auto refuses beyond 3 levels (`AUTO_MAX_DEPTH`).
- **Live notes** let a person steer or stop a run while it works ([Live notes](live-notes.md)). A flow can refuse them with `"live_notes": false`.

## Honest results

- `"must_edit": true` fails a run that changed nothing, and `"outputs"` fails one that didn't produce its files.
- `"check"` runs any command after the agent, such as tests, a linter or a schema check. If it fails, the run fails.
- An agent that can't finish says `AUTO_FAILED: <reason>`, and auto reports that reason.
- A Claude Code run whose result says it ended in an error (out of turns, an API error) fails, even when the CLI exits with code 0.
- A failed run can be continued with `auto resume`, keeping the work that succeeded ([Resuming](resuming.md)).

## Checking a download

Every file of a release from 0.3.5 on comes with a signed build-provenance attestation: proof that it was built by this repository's release workflow, from the tagged commit, and not changed since. With the GitHub CLI:

```bash
gh attestation verify auto_0.3.5_amd64.deb --repo leondavi/auto
```

Releases before 0.3.5 have no attestation; check those against the release's `SHA256SUMS` (`sha256sum -c SHA256SUMS --ignore-missing`).

## Where the protections end

- **Allowed commands aren't checked against read-only folders.** An allowed `git -C * checkout *` could still change a read-only folder. auto warns when an allowed command could reach one, and checks the folder after each step.
- **Gemini and Copilot** don't enforce read-only folders and can't be narrowed with `tools`. The agent is told, auto warns, and a changed folder fails the step afterwards. auto can tell you it changed; it can't stop the change or undo it.
- **Codex under `edits` ignores `allow_commands`**: its sandbox, not the list, decides which commands run.
- **Cost caps count only Claude Code.** A run on another agent isn't stopped by `--max-cost`.
- **Your agent CLI's own settings still apply.** auto's flags are added to the settings the CLI reads itself, they don't replace them. A Claude Code allow rule in `~/.claude/settings.json`, or in the work folder's `.claude/settings.json` or `.claude/settings.local.json`, lets the agent run commands that are not in `allow_commands`, under `plan` too, and hooks there run on every tool call. A headless run skips Claude Code's folder-trust question, so this holds for a folder you just cloned. auto warns before the run (and in `--dry-run`) when the work folder's Claude Code settings have `permissions.allow` rules or `hooks`. Copilot's saved approvals and a trusted folder's Gemini settings work the same way. Run flows in folders whose agent settings you trust.
- **Copilot loads a shared folder's own agents and skills.** Copilot treats `.github/agents` and `.github/skills` in every folder it is given (`--add-dir`), read-only folders included, as trusted configuration. Don't give Copilot a read-only folder you don't trust, such as someone else's checkout.
- **Gemini CLI runs only in folders you trust.** Headless, it refuses a folder nobody trusted. auto reports this, doesn't retry Gemini, and goes on to the fallback agent if there is one. auto doesn't trust the folder for you, because trusting it also loads that folder's own Gemini settings and MCP servers: open `gemini` there once and trust it.
- **Custom agents** get no autonomy setting and no command rules: they do what their command line allows.
- **Approval in a terminal** (starting a timer without `--yes`, flushing timers, `--hard` notes) shows that something answered at a terminal, not that a person did: a program can fake a terminal. It stops an agent acting by mistake; your agent CLI's own permission prompt for running `auto` is the other half.
- **`full` autonomy** removes the command allowlist. Use it only in a container or a disposable checkout.
- **auto uses your agent's own sign-in.** No API key goes through auto, and auto sends nothing anywhere itself. What the agent sends to its own provider is between you and that provider.

## Nothing behind your back

auto asks before it creates its folder. It never changes your settings, flows, prompts or skills unless you ask.

auto keeps running in the background only when you ask: a background dashboard (at most 4 hours) and [timers](timers.md) you approved. Every timer is listed by `auto timer list` with what it may still run and spend. Nothing is registered with launchd, systemd, cron or Task Scheduler, so a restart ends them all.

See also: [Flow format](../technical/flow-format.md) for every field · [Configuration](../technical/configuration.md) · [Agent guide](../../agent_start_here.md).
