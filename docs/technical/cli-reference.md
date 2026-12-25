# CLI reference

Run `auto --help` or `auto <command> --help` for the same information in your terminal.

## Commands

| Command | What it does |
|---|---|
| `auto ui` | The interactive UI (also `auto --ui`). |
| `auto <flow> [options]` | Run a flow. `auto run <flow>` does the same when a flow name clashes with a command. |
| `auto list [flows\|prompts\|skills] [--json]` | List what you have (also `auto --list`); `--json` for agents and scripts. |
| `auto guide` | Print the guide for AI agents ([agent_start_here.md](../../agent_start_here.md)), with its links to the docs pointing at this version's files on GitHub. |
| `auto show <flow> [--json]` | A flow's prompts, skills, targets and agent — with ✓/✗ for missing pieces; `--json` includes the prompt and skill texts. |
| `auto create "<description>"` | Your agent drafts a flow; you approve it. `--name`, `--brand`, `--yes`, `--to DIR` (save into `DIR/flows`, `DIR/prompts`, `DIR/skills` instead of the auto home). Without a terminal it needs `--yes`, and refuses before the agent drafts anything (so nothing is paid). |
| `auto new <name> [--to DIR]` | Blank flow + prompt to fill in by hand, in the auto home or in `DIR`. |
| `auto teach [--to AGENTS] [--user] [--out DIR] [--force]` | Install the `auto-flows` skill into your agents (`--to claude,codex`; default all), so they can write flows: user-wide with `--user`, else into the project in `--out` (default: this folder). `--force` overwrites an existing skill. |
| `auto export [flows…]` | Write flows as native commands + skills. `--to claude,gemini`, `--user`, `--out DIR`, `--force`, `--dry-run`, `--link` (symlink skills), `--check` (fail if exports are out of date), `--json`. |
| `auto compare <flow> -b a,b` | Same flow on several agents. `-p`, `--var`, `--check`, `--judge`, `--timeout`, `--keep DIR`, `--max-cost USD` (the whole comparison, judge included; default: the flow's `max_cost`), `--dry-run`, `--json`, `--report`, `--markdown`. |
| `auto runs [--here] [--status S] [--tag T] [--flow F] [--limit N] [--json]` | The run history, newest first: each run's id, flow, status, when it started, its folder and cost (a chain's links are listed under their chain). `--here`: runs started in this folder or one inside it. `--status running\|done\|error\|interrupted`. `--tag T`: runs labelled `T` (`--tag` when they ran). `--flow F`: runs of flow or chain `F`. `--limit N` (default 20; 0 = all). `--json`: `{kind: "runs", history_dir, runs: [{id, kind, flow, status, started_at, finished_at, cwd, cost_usd, units, units_ok, tags, error, resumed_by, resume}]}`, where `resume` is the command that continues a failed run not resumed yet (exactly the runs `auto resume <id>` takes: not one an agent handover continues). A run still marked running whose process is gone shows as `interrupted` at once. |
| `auto takeover [NAME] [--json]` | The receiving side of a handover: take over the only one waiting here (or the named one), or list them to choose from. See [Agent handover](../guides/agent-handover.md). |
| `auto kat check <file> [--root DIR] [--max-bytes N] [--json]` | Run the KAT gate on a findings packet (a JSON file, or a saved agent reply ending with a ```` ```kat ```` block): which quotes were found and where, what was demoted or left out. Exit 1 when the packet is refused. See [Findings (KAT)](../guides/chains.md#findings-kat). |
| `auto kat show <kat.json> [--json]` | A chain link's saved findings, looked at again now (fresh, grew, moved, changed, stale), and the exact section the next link receives. |
| `auto handover --to BRAND [--source BRAND:ID\|BRAND:last] [--since SHA] [--writer BRAND] [--task TEXT]` | Hand the work in this repo to another agent session, checked step by step (release → accept). Without `--task` the target opens interactively, so it needs a terminal; from a script or an agent's shell, pass `--task`. Subcommands: `new`, `next`, `check`, `status`, `detach`, `cancel`; those that take a handover take its name or id either as a word (`auto handover status amber-otter`) or as `--id`. See [Agent handover](../guides/agent-handover.md). |
| `auto resume [ID] [--note TEXT] [--recheck] [--continue] [--from N] [--as-is] [--again] [options]` | Continue a failed or interrupted run, keeping the work that succeeded. **A flow run:** units that succeeded are kept (not run or paid for again); failed units run again, told why they failed; units an interrupted run never finished run too. **A chain:** continues from the link that broke. `--note` adds an instruction to the run's own note. `--recheck`: you fixed the files by hand, so check them again without running an agent. `--continue` (flow runs): reopen each failed unit's own agent conversation (Claude Code: a copy of it). `--from` and `--as-is` are for chains. Options such as `--brand`, `--var`, `--jobs` or `--max-cost` override the original run's; `--max-cost` covers what the resume spends. Without an id: the newest unfinished run started in this folder (or a folder inside it); a run from another folder needs its id. See [Resuming a failed run](../guides/resuming.md). |
| `auto note [RUN] "TEXT" [--now\|--hard [--yes]] [--file PATH] [--json]` | Add a note to a run in progress: guidance the agent gets while it works. Soft (the default): after its next tool call, or before it finishes (Claude Code), or at the next natural pause (other agents: the next step, file, link or retry). `--now`: its next tool call is refused with the note as the reason (Claude Code). `--hard`: auto stops the agent and continues the same conversation with the note; it shows the cost first and asks, or needs `--yes` without a terminal. `--file`: only the unit of an `--each` run working on that file. Without an id: the run in progress started in this folder. See [Live notes](../guides/live-notes.md). |
| `auto note --list [RUN] [--json]` | A run's notes: level, status (waiting · delivered · not delivered), and where and how each was delivered. |
| `auto <flow> --every DUR [--times N] [--for DUR] [--until CMD] [--if CMD] --max-cost USD [--yes]` | Start a **timer**: auto runs the flow, waits, and runs it again — at most `--times` runs (default 1), within `--for`, under one cap for all runs, stopping after failed runs in a row. Needs approval (a terminal, or `--yes`). See [Timers](../guides/timers.md). |
| `auto timer list [--all] [--active\|--ended] [--json]` | This folder's timers (or every folder's), active and ended, with why each ended, and the flush log. |
| `auto timer status [FLOW\|ID] [--all] [--ended] [--json]` | How the timers of a flow (or one timer) are doing: runs done, passed, failed, timed out and left; time and money left; next run; paused, stopped or flushed, and by whom. |
| `auto timer show <ID> [--json]` | One timer's whole record: schedule, every run, spend, next run, how it ended. |
| `auto timer pause <ID> [--json]` / `auto timer resume <ID> [--json]` | Hold its runs (a run in progress finishes; the lifetime keeps counting) / let it go on. Same permission as `stop`, except that only a person may resume a timer a person paused. |
| `auto timer wait <ID> [--next \| --after N] [--timeout SECS] [--json]` | Wait until it ends (exit 0 `done`/`until`, 1 otherwise), or with `--next` until a run you haven't seen ends (`--after N`: you've seen N; exit 0 when the new runs passed, 1 when one failed, 3 when the timer ended with no new run). Exit 2 on timeout. JSON: the summary (without `last_run` when `new_runs` has runs), `new_runs`, `seen`. |
| `auto timer stop <ID> [--now]` | Stop it after its current run (`--now`: interrupt it). From its own folder (or one inside it) no approval is needed; from anywhere else a person confirms in a terminal. |
| `auto timer flush [--all] [--now]` | Stop every active timer started in this folder (or all). A person confirms in a terminal; no `--yes`. |
| `auto dashboard [--port N] [--no-open]` | Web dashboard of every run, live (also `auto web`, or `w` in the UI). In a terminal it asks whether to run in the background. Without a terminal it needs `--background` or `--foreground`, and otherwise exits with status 1 naming them (so a script or an agent never waits on a server by accident). |
| `auto dashboard --background` / `--foreground` | Skip the question. A background dashboard keeps serving for up to 4 hours, even after the terminal closes. |
| `auto dashboard --status` / `--stop` | Where the background dashboard is and how long it has left / stop it now. |
| `auto scan [--apply] [--json]` | Find installed agent CLIs (also `auto --scan`, text only); `--apply` saves paths and fixes the default; `--json` for agents and scripts. |
| `auto config [show\|keys\|get\|set\|unset\|reset\|path]` | Read or change settings. `show` prints the settings as JSON on stdout (the file's path goes to stderr). `reset` asks first, or needs `--yes` without a terminal. |
| `auto init` | Write the starter flows into your folders. |

Global option: `--home <DIR>` picks the auto home (also accepted after a flow name). auto warns when that folder doesn't exist.

A flow's name can't be a command's (`list`, `ls`, `runs`, `timer`, …): `auto new` and `auto create` refuse those names. A flow file with such a name from before runs with `auto run <name>`.

The personal home (`~/.auto` with three starter flows) is created the first time you run `auto`, `auto list`, `auto show`, a flow, or a command that writes flows; never by a command asked for `--json`, and never by read-only commands such as `config`, `runs`, `timer`, `note` or `kat`. The welcome goes to stderr.

### Saving somewhere else: `--to DIR`

`auto create … --to DIR` and `auto new <name> --to DIR` write into `DIR/flows`, `DIR/prompts` and `DIR/skills` (when `DIR` is an auto home, the folders its `auto.config.json` names). A flow finds its prompts and skills by name, so they are always saved together. Nothing is overwritten: a name that already exists there is refused.

When auto won't find the new flow from the current home, it says how it will:

- `DIR` has an `auto.config.json`: run auto in that folder (`cd DIR && auto <flow> …`).
- otherwise: the `auto config set flows_dirs "…"` (and `prompts_dirs`, `skills_dirs`) commands that add it to this home's folders, or run it once with `auto --home DIR <flow> …`.

## Flow run options

| Option | Meaning |
|---|---|
| `-p, --path <PATH>` | Target file, folder or glob; repeatable. Replaces the flow's `files`. A glob doesn't go into hidden folders, or into `node_modules`, `target`, `venv` and `__pycache__` unless the pattern names that folder as a whole path part (`target/**/*.rs`); auto says how many files it skipped there. A glob that matches no file, a flow that needs a target and got none, or a missing required `--var` is refused before the run starts (and isn't recorded as a run). A plain path that doesn't exist yet is only warned about ("the agent may create it"), since a flow may write a new file. A word after the flow name without `-p` is refused with a hint (`auto fix a.md` → `auto fix -p a.md`). |
| `--var KEY=VALUE` | Fill `{{KEY}}` in prompts; repeatable. A key the flow (or no link of a chain) declares or uses anywhere (`{{KEY}}`, or `$AUTO_VAR_KEY` in a check) is warned about, with the nearest name it uses: a misspelt key would otherwise be ignored. |
| `-b, --brand <BRAND>` | Agent for this run. |
| `-m, --model <MODEL>` | Model for this run. |
| `--autonomy plan\|edits\|full` | What the agent may do without asking. |
| `--dir <DIR>` | An extra folder the agent may use, such as a log folder (repeatable, or comma-separated). Also accepted as `--add-dir` and `--include-directories`. Each agent gets its own flag for it, relative to where you run auto. In a chain it applies to every link, and `auto resume` keeps it. The root, top-level, home and credential folders are refused (see [Folder access](flow-format.md)). |
| `--read-dir <DIR>` | An extra folder the agent may read but must not change, such as reference data (repeatable, or comma-separated). Claude Code blocks the agent's file edits there and Codex's sandbox keeps it read-only; for other agents auto warns and only tells the agent. Commands the flow allows with `allow_commands` aren't checked against it, and auto warns when that applies (see [Read-only folders](flow-format.md)). Kept by `auto resume`. |
| `-n, --note <TEXT>` | Extra instruction appended to the prompt. |
| `--dry-run` | Print the exact prompt and command, and the folders the agent may use; run nothing. With `--each` or `--batch`, how many runs there will be and the first one's plan (its own `{{path}}`, prompt and checks), and the same refusals as the real run. For a chain, every link's folders and command, then the first link's prompt. With `--json`, the same as data: `units` (how many runs) and `batch`, every step's whole `prompt` (as auto sends it) and `system` text, the command (`program`, `args`), `checks` with placeholders filled in, and for a chain every link (`kind: dry_run_chain`, `links[]`, each with its `kat` budget and `handover_check`). |
| `--each` | One run per target instead of one for all. |
| `--batch <N>` | Like `--each`, but each run gets up to N targets: fewer agents, each started once. The flow's prompt, outputs and check must use `{{files}}`, not `{{path}}` (auto refuses otherwise). |
| `-j, --jobs <N>` | Parallel runs (with `--each` or `--batch`; without them auto warns that it does nothing). |
| `--retries <N>` | Extra attempts per agent (back-off 1 s, 2 s, 4 s … max 30 s). An agent whose CLI can't be started at all (a broken install), or whose account reached a usage limit, isn't retried: the next `--fallback` agent takes over at once. |
| `--fallback a,b` | Agents to try next when the main one fails or isn't installed. |
| `--timeout <SECS>` | Stop an agent step after this long (at least 1 second). Checks get the same limit, and have none without it. |
| `--check <CMD>` | Command that must pass afterwards (`AUTO_FLOW`, `AUTO_TARGETS` are set). `{{placeholders}}` are inserted safely quoted (`{{files}}` = every target), as whole arguments or inside quotes of your own (`"{{out}}/index.json"`), so a file name can never run as a command. It runs in addition to the flow's own `check`, never instead of it (since 0.3.0). In a chain it runs after the last link. |
| `--tag <NAME>` | Label the run (repeatable, or comma-separated: `--tag weekly,client-x`). `AUTO_TAGS` adds more (handy in CI). Tags are 1–40 letters, digits or `- _ . / : @ +`; they appear in `--json` reports and on the dashboard, where you can filter by them. Chains pass them to every link; `auto resume` keeps them. |
| `--then <FLOW>` | Then run this flow on what the previous one handed over (repeatable). This makes a [chain](../guides/chains.md). |
| `--max-cost <USD>` | Stop before the next agent step once the run has spent this much (as reported by the agent). In a terminal, auto asks whether to raise the cap. No cap, no limit. A Claude Code step that times out (or is killed) before it reports its cost counts as the rest of the cap it was given, its most it could have spent, so a retry is never handed the whole cap again; the run's total is then marked partial. |
| `--raise-cost <USD>` | With a cap: how much to offer to raise it by when it's reached (default: the cap again). Without a cap auto warns that it does nothing. |
| `--json` | JSON report on stdout. |
| `--report <FILE>` | JSON report to a file. |
| `--markdown <FILE>` | Append a Markdown summary (e.g. `$GITHUB_STEP_SUMMARY`). |
| `-- <args>` | Pass remaining arguments to the agent CLI. |

### Timer options

Given `--every` or `--delay`, the run starts a [timer](../guides/timers.md) instead of running once. At most 5 timers are active at once per run-history folder, which all of a user's projects share; `auto timer status --json` and the `--dry-run --json` preview show `slots` (`active`, `max_active`, `history_dir`).

| Option | Meaning |
|---|---|
| `--every <DUR>` | Run again this long after each run ends (`90s`, `15m`, `1h30m`; at least 1 minute). Needs `--times N` or `--if CMD` (with one run it would repeat nothing). |
| `--delay <DUR>` | Wait this long before the first run (default: now). |
| `--times <N>` | Most runs (default 1, at most 100). Several runs need `--every`. |
| `--for <DUR>` | Lifetime (default: every run plus an hour; at most 24h). |
| `--until <CMD>` | End early once this command passes; checked before every tick and right after each run. |
| `--if <CMD>` | At each tick, run the flow only if this command passes (no agent otherwise; needs `--every`). |
| `--max-failures <N>` | Failed runs in a row before it stops (default 2). |
| `--max-cost <USD>` | With a timer: required, and the cap of all its runs together. |
| `-y, --yes` | Approve without a terminal (the user agreed to the preview `--dry-run` prints). Not enough for a flow with `full` autonomy or for arguments to the agent CLI (after `--`): those need a person at a terminal. |

`--report`, `--markdown` and `--raise-cost` are refused with a timer; read its runs with `auto timer show <id> --json`.

## Exit status

| Status | Meaning |
|---|---|
| `0` | Success: every run succeeded, or the command did what it was asked. |
| `1` | A run failed (a unit, a check, a broken chain link; its report is still written), or the command was refused: an unknown flow, agent, run or timer id, a flow file that doesn't parse, a target or variable missing, no terminal to confirm in, a KAT packet refused (`auto kat check`), exports out of date (`auto export --check`), a handover stage not passing (`auto handover check`). `auto timer wait`: the timer ended other than `done`/`until`, or (with `--next`) a new run failed. |
| `2` | The command line didn't parse (an unknown option, a missing argument, a bad value): clap's message is on stderr. Also `auto timer wait --timeout SECS` when the time ran out. |
| `3` | `auto timer wait --next`: the timer ended without a new run. |
| `141` | Whoever read stdout went away (`auto … \| head`). |

Telling a usage error from a `timer wait` timeout (both `2`): with `--json`, a usage error prints `{"kind": "error", "exit": 2, …}` and a timeout prints the `{"kind": "timer_wait", "exit": 2, …}` summary; the `timer_wait` object is printed only when the wait really timed out. Without `--json`, a usage error leaves stdout empty and starts its stderr message with `error:`, and a timeout prints the timer's state and "still active: the wait timed out".

## JSON output

With `--json`, stdout carries exactly one JSON document, and everything for people (progress, warnings, the welcome, questions) goes to stderr.

- **Errors.** A command asked for `--json` that fails before or outside a run prints one object, with the same exit status as without `--json`:

  ```json
  {"kind": "error", "error": "no flow named 'triage'", "hint": "run `auto list` to see the flows (`auto list --json` for agents)", "exit": 1}
  ```

  `hint` (what to do next) is `null` when there is none; `exit` is `1`, or `2` for a command line that didn't parse. A run that started prints its report instead, even when it failed.
- **`kind`.** Objects say what they are: `catalog` (`auto list`), `flow` / `chain` (a run report, and also `auto show --json`, which you tell apart by its `source` and `prompt_texts`), `dry_run`, `dry_run_chain`, `compare_dry_run`, `resume_dry_run` (`auto resume --dry-run --json`: `resumes` is `flow` or `chain`; `kept`, `redo` with each unit's `reason` and the `previous` text added to its prompt, `warnings` (with `--continue`: the units that would start fresh, and why), and the first unit's `plan`; for a chain `from_link`, `kept_links`, `restore` and every link's `plan`), `scan` (`auto scan --json`: `agents[]` with `id`, `found`, `path`, `version`, `default`; `default_installed`, `suggested_default`), `runs`, `notes` (`auto note --list`), `note` (a note added), `kat_check`, `takeover_list` / `takeover`, `timer` (`auto timer show`: the whole record; a timer started, `stop`, `pause`, `resume`: its summary), `timers`, `timer_status`, `timer_wait`, `timer_preview`, `flush`, and `error`. `auto export --json` and `auto handover status --json` print bare arrays; `auto kat show`, `auto handover new/check/next` and `auto compare` print objects without `kind`.
- **Ids.** `id` is the canonical run id in every report and listing; `run_id` (flow reports) and `chain_id` (chain reports) are older names of it, kept for existing scripts.
