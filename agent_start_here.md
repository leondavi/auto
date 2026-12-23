# auto — start here (for AI agents)

You are an AI agent (Claude Code, Copilot CLI, Gemini CLI, Codex or similar) and a user wants you to use **auto**. This page is all you need. (Also available offline: run `auto guide`.)

**auto** runs saved *flows*. A flow is a JSON file naming prompt(s), skills (conventions) and target files. `auto <flow> --path <file>` hands that work to an agent CLI headlessly. The slogan: *set the route once, auto drives the distance.*

Humans use auto through `auto ui` and short commands. You use the same commands, plus `--json` everywhere you need to read results.

**The main idea: compose before you build around auto.** A flow is one agent job. A chain is several jobs whose handovers auto checks. A `check` is any shell command, and it can pass or fail a run. Together these cover most workflows: setup steps, validators, schema checks, scoring, blind grading, waiting for a person's approval, tracking accuracy. So before you write a wrapper script, loop or notes file around auto, or ask for a new auto feature, see whether it is a chain of small flows. [Section 3](#3-compose-most-workflows-are-a-chain-of-flows) shows how.

---

## 1. Orient yourself (read-only, free)

Run these first. None of them starts an agent or costs money.

```bash
auto --version                 # is auto installed? (else: see "Install" below)
auto list --json               # flows, prompts, skills + the auto home and default agent
auto show <flow> --json        # one flow in full: vars, files, prompt and skill texts, command, warnings
auto --scan                    # which agent CLIs are installed
auto config path               # where the settings file is
```

`auto list --json` gives you, per flow: `name`, `description`, `command`, `vars` (with `required`, `default` and `description`), `files` (its default targets), `prompts`, `skills`, `autonomy`, `tools` (absent means every tool), `retries`, `fallback`, `check` and `source` (its file). Pick the flow whose `description` matches the user's request. If none does, compose one: see sections 3 and 5.

## 2. Run a flow

**Always preview first.** `--dry-run` prints the exact prompt and command without running anything:

```bash
auto <flow> --path notes.md --dry-run
```

Then run it, asking for a machine-readable report:

```bash
auto <flow> --path notes.md --json            # report on stdout
auto <flow> --path notes.md --report out.json # report in a file (human output stays on the terminal)
```

| You need | Add |
|---|---|
| a target file, folder or glob (repeatable) | `--path FILE` (`-p`) |
| a value for a `{{name}}` in the prompt | `--var name=value` (required vars are listed by `auto show --json`) |
| one run per file | `--each` |
| several at once | `--jobs 4` (`-j 4`, with `--each`) |
| several files per agent | `--batch 10` (like `--each`; the prompt must use `{{files}}`) |
| a specific agent or model | `--brand claude` · `--model opus` |
| resilience | `--retries 1 --fallback codex,gemini` |
| a hard time limit per agent step | `--timeout 600` |
| a folder outside the work folder (logs, data) | `--dir ../logs` (or `"dirs"` in the flow) |
| a folder the agent may read but not change | `--read-dir ../data` (or `{"path": "../data", "read_only": true}` in `"dirs"`) |
| a label to find the run later | `--tag <name>` (the user's dashboard can filter by it) |
| a pass/fail condition afterwards | `--check "npm test"` (added after the flow's own `check`: this is how a project adds its own tests to a shared flow or a skill's gate) |
| read-only behaviour | `--autonomy plan` |
| the same flow again later, or every N minutes | a timer: `--every 15m --times 4 --max-cost 2` (see below) |
| the exact prompts, as data | `--dry-run --json` (every step's whole `prompt`, `system` text, command and `checks`; for a chain, every link's) |

**Run steps with auto, even from inside an agent.** If you are an agent (Claude Code, say) running flows for the user, run `auto <flow> …` yourself: auto starts the agent, applies the flow's checks, retries and KAT, and records the run with its cost and tokens (`--json` prints the report; the run history keeps it). Don't copy prompts out of `--dry-run` into your own subagents: that drops everything auto checks, and you end up keeping the run log by hand. If a step really must run in your own subagent, take its prompt from `--dry-run --json` (`steps[].prompt`, plus `system`), never from the display, and run its `checks` yourself afterwards.

**Honest failure.** Flow prompts end with an instruction to the agent doing the work. If it couldn't complete the task, it ends its reply with `AUTO_FAILED: <reason>`, and auto marks the run failed with that reason. Work that is done but that the agent couldn't test itself (a headless run refused its test command) is not reported as a failure: testing the result is what a flow's `check` is for. Flows can also declare `"outputs"` (files that must exist afterwards) or `"must_edit": true` (a target must change). A run that "succeeds" without producing them is reported as failed.

Retries and fallback agents receive the previous attempt's failure (for example the check's output), so a retry is a fix, not a redo. A retry by the same agent continues the failed attempt's conversation, so it keeps what it already read (`"retry": "fresh"` in a flow to start over instead).

**When a run fails, continue it; don't start over.** A failed run's `--json` report has `id` and `resume` (`auto resume <id>`). Resuming keeps every unit that succeeded (not run or paid for again) and runs the failed ones again, each told why it failed:

```bash
auto resume <id> --dry-run                          # what is kept, what runs again, and what each unit is told
auto resume <id> --note "the fixture lives in tests/data"   # a correction for the units that run again
auto resume <id> --recheck                          # you fixed the files yourself: check them, no agent
auto resume <id> --continue                         # back into each failed unit's own conversation
```

Options such as `--brand`, `--var`, `--retries` or `--max-cost` override the original run's. A run is resumed once; resume the newest run of the line (its report's `id`), or pass `--again`.

**Steer a run in progress; don't restart it.** While a run is going, a person (or you) can add a note the working agent gets while it works:

```bash
auto note "the fixture lives in tests/data"            # soft: after the agent's next tool call
auto note <id> --now "don't edit the migrations"       # its next tool call is refused, with the note
auto note <id> --hard --yes "stop the full test run"   # stop it, continue the same conversation with the note
auto note --list <id> --json                           # each note's status, and where and how it was delivered
```

Use a soft note by default. Use `--now` when the agent is about to do the wrong thing. Use `--hard` only for an agent stuck in one long step (a long build or test run): it re-sends the conversation so far, so it costs about one more step. Claude Code gets notes between tool calls; other agents get them at the next natural pause (the next file, step, link or retry), and `auto note` says which applies. A finished or failed run takes no notes: use `auto resume <id> --note "…"`. A flow can refuse notes with `"live_notes": false`. As an agent you may add soft and `--now` notes (up to 10 per run), but never `--hard` on the run you are part of. Details: [docs/guides/live-notes.md](docs/guides/live-notes.md).

**Chains.** `auto <flow> --then <flow2>`, or a flow file with `"chain": [...]`, runs flows in order. Each link works on the previous one's `outputs` (else the same files), and auto checks every handover. A broken chain exits non-zero; its `--json` has `broken_at`, `reason` and `resume`. Prefer `auto resume <id>` over re-running from scratch, so the links that worked aren't paid for twice. `--recheck` re-verifies a handover you fixed by hand without running the agent. Details: [docs/guides/chains.md](docs/guides/chains.md).

**Findings between links (KAT).** A chain's handover passes files; `"kat": true` on a link also passes what it *learned*, checked. Use it for diagnose then fix, or triage logs then act; leave it off when the output file already says everything. If you are the link asked for findings, end your final reply with the ` ```kat ` block the prompt describes: claims are only things you saw, each quoting a file you did not write in this step, word for word; inferences go under `hypotheses`. A quote proves only that the text is in the file: "the log stops after `swap: waiting`" is a claim, "the swap stalled" is a hypothesis (the run may have stopped early), and a line quoted from a review or earlier findings shows what *that document says* ("reviews/r2.md says …"), so check it at the source before you claim it. Keep the packet well under its budget (12 KB unless the link sets `"kat": {"max_bytes": N}`; raise it for links that review a lot); over it, auto cuts in a fixed order (the `shows` notes and extra quotes first, open questions last). You can test your packet with `auto kat check <file>`. If you are the link that receives findings, treat them as leads: confirm the claim your plan depends on most, and where the repository disagrees, the repository wins. If the block says something was cut, read the whole packet at the path it gives (its folder is readable to you) instead of investigating again. Details: [docs/guides/chains.md#findings-kat](docs/guides/chains.md#findings-kat).

**Repeat a flow on a timer; don't loop or poll yourself.** When work repeats (check the inbox every 15 minutes, re-run until CI is green, one run in half an hour), start a timer instead of waiting and re-running the flow in your own conversation, which re-reads your whole context on every check:

```bash
auto triage --every 15m --times 8 --max-cost 2 --until 'test -f DONE' --dry-run   # show the user this preview
auto triage --every 15m --times 8 --max-cost 2 --until 'test -f DONE' --yes --json # after their go-ahead; keep "id"
auto timer wait <id>            # until it ends (Claude Code: as a background command)
auto timer wait <id> --after N --json   # after a run you haven't seen (N = the last "seen"): exit 0 passed, 1 failed, 3 ended
auto timer status triage --json # per timer of the flow: runs {done, ok, failed, timed_out, left}, time {left_s, next_in_s}, cost {spent, left}, status (paused?), end, stop, last_run {output, record}
auto timer show <id> --json     # the whole record: every run (run_id, ok, reason, cost_usd)
auto timer pause <id>           # hold it (a run in progress finishes; the lifetime keeps counting); auto timer resume <id>
auto timer stop <id>            # you're done early (no approval needed from the folder you started it in)
```

A timer always has a count (`--times`, default **1**, at most 100; `--every` needs `--times N` or `--if`), a lifetime (`--for`, at most 24h), one `--max-cost` for all its runs (required), and it stops after `--max-failures` failed runs in a row (default 2). **At most 5 timers are active at once for the whole run-history folder, which every project of the user shares**: other projects' timers count too. Check `slots` (`active`, `max_active`) in `auto timer list --json` before you start one; if none is free, stop one of your own or ask the user, never another project's. `--until CMD` ends it early when the command passes; `--if CMD` skips a tick, so no agent starts, unless the command passes (`auto timer wait --next` wakes only after a run, never on a skipped tick). That is the cheap way to poll: a shell check decides whether there is work. Both are always capped by the count. Each run is an ordinary run tagged `timer:<id>`. Starting a timer needs the user's approval: show them the `--dry-run` preview, then pass `--yes`. A flow with `full` autonomy, or arguments for the agent CLI after `--`, needs the user to confirm in a terminal of their own. Never flush timers yourself: `auto timer flush` needs the user at a terminal, so ask them to run it in a terminal of their own (or to flush in `auto ui`). Ended timers stay listed with why they ended (`flushed` included), so `auto timer list --json` tells you what happened. Timers never survive a restart, and you can't start one from inside an auto run. Details: [docs/guides/timers.md](docs/guides/timers.md).

**Cost.** `--max-cost 2` caps a run's spend (in a terminal auto asks whether to raise it; for you, without a terminal, it stops). Use it for chains and big `--each` runs.

**Exit status:** `0` means every run succeeded; non-zero means at least one failed, or the run couldn't start (the message says why). A run that started writes its report either way; with `--json`, a run that couldn't start prints one `{"kind": "error", "error": …, "hint": …}` object instead. Every exit status: [CLI reference](docs/technical/cli-reference.md#exit-status).

**Reading the `--json` report:**

```text
ok                                   true when every unit succeeded
totals.{units, ok, failed, usage}    usage = {input_tokens, output_tokens, cost_usd} when the agent reports it
units[].targets                      the file(s) this unit worked on
units[].ok, units[].brand            outcome and the agent that finished it
units[].reason                       on a failed unit: why, in one line
units[].attempts[]                   every try in order: brand, attempt number, ok, error
units[].attempts[].steps[].output    the agent's final message (what it did)
units[].attempts[].steps[].error     why it failed (end of stderr, "timed out", …)
units[].attempts[].check             {command, ok, output} when a --check ran
```

Summarise `units[].attempts[-1].steps[-1].output` for the user, and report any unit with `ok: false` together with its `reason`.

Every run is also recorded as `<id>.json` (same shape, plus timing, and the `home` it used) in one per-user history folder: `~/Library/Application Support/auto/runs` on macOS, `~/.local/state/auto/runs` on Linux, or `%LOCALAPPDATA%\auto\runs` on Windows (`AUTO_HISTORY_DIR` overrides it). The user can watch runs live with `auto dashboard`, and you can read those files to see past runs. A record's top-level `status` is `done`, `error` or `running` (a `running` record that hasn't been updated for 30 seconds was interrupted), and `error` says why a run failed. Records written before auto 0.2.0 say only how many units failed; the reason is in `units[].attempts[]` (the dashboard shows it for you).

## 3. Compose: most workflows are a chain of flows

Before you script around auto or ask for a new feature, map the need onto these parts:

| Part | What it gives you |
|---|---|
| **flow** | One agent job: prompts, skills, targets, `outputs`, `must_edit`. |
| **chain** (`"chain": [...]`) | Flows in order. Each link works on what the previous one handed over, and auto checks every handover. |
| **`check`** (on a flow or a chain link) | Any shell command. It runs after the agent, and a non-zero exit fails the run or breaks the chain at that link. Use it as a validator, a schema check, a scorer, a post-step, or a gate. |
| **`"kat": true`** (on a chain link) | The link hands the next one checked findings: claims quoting files, hypotheses, where to look. auto checks every quote before it travels and again on delivery. For diagnose then fix, triage then act. |
| **`tools`** | Each link's agent loads only its own flow's tools: an investigator `["read"]` (plus `"shell"` if it runs scripts), a fixer `["read", "edit"]`. Narrow links are cheaper links. |
| **`allow_commands`** | Lets the link's agent run your helper script (e.g. `"python3 -I *prep.py*"`). That gives you a deterministic step inside the chain. |
| **per-link `model` / `brand` / `vars`** | A cheap model for mechanical links and a strong one for judgment. The same flow can be reused with different settings. |
| **`auto resume <id> --recheck`** | Re-runs a broken link's checks without paying for its agent again, then continues the chain. This is how a chain waits for a person. |
| **a skill folder** | A home for shared helper scripts, reachable as `{{skill_dir:<skill>}}` in prompts and in checks. |
| **a timer** (`--every`, `--times`, `--until`, `--if`) | The same flow again later or every N minutes, bounded and approved once, with no agent waiting in between. |
| **run history** (`--tag`, the `<id>.json` files) | A record of every run you can read later, e.g. to count results per tag. |

**Split only when it pays.** In auto's [benchmarks](docs/benchmarks/README.md), one agent alone was the cheapest way to do a job one agent can do: every split adds turns and cost. Split when the steps need different models, tools or permissions, when a person approves between them, when the evidence is expensive to find (KAT findings cut what the next agent read by about a third), or when the work crosses sessions, agents or hours. For many files, `--each` gives each one a fresh, small context, and `--batch N` gives each agent a few files when they are small. For a short follow-up in a chain (investigate then fix), `"session": "continue"` on the second link continues the first link's conversation instead of paying for a new agent.

Recipes, all built from those parts:

- **Setup before the agent works** (fetch logs, build a scratch copy): a first link on a cheap model whose prompt says *run `python3 -I {{skill_dir:tools}}/fetch.py {{out}}` and report the result*, with that command in its `allow_commands`. A link's agent is always started, so a script step costs one small agent call.
- **Cleanup or a post-step:** the last link's `check` (`"check": "sh {{skill_dir:tools}}/cleanup.sh && test -s {{out}}/report.md"`).
- **Validate output against a JSON schema:** one shared script in a skill folder, used as the check of every flow that needs it: `"check": "python3 -I {{skill_dir:schemas}}/validate.py {{skill_dir:schemas}}/verdict.schema.json {{out}}/verdict.json"`. That replaces a separate checker per flow.
- **Approval gate (a person in the loop):** give the link before the gate `"check": "test -f {{out}}/APPROVED"`. The chain stops there as *broken*, with the files ready to review. Tell the user what to look at and what to type: approve with `touch <out>/APPROVED && auto resume <id> --recheck`. To reject, they edit the work or the prompt, then run `auto resume <id>` to run that link again. After the first resume of a run, add `--again`.
- **Blind grading with canaries:** `blind_prep` (cheap model; it runs a script that shuffles the items, replaces their ids with opaque ones, plants known-bad canaries, and keeps the key in a folder the grader isn't given) → `grade` (strong model, no `allow_commands`, `outputs` = the grades file) with `"check": "python3 -I {{skill_dir:grading}}/unblind.py ..."`. The script restores the ids, scores the grades, and exits non-zero if any canary was graded wrong.
- **Spot checks and accuracy history:** a `spot_check` link samples N units of a flow's output into a review file, and a gate waits for the person's right/wrong marks. A final check appends them to an accuracy file per flow (e.g. `accuracy/<flow>.jsonl`), so "can I trust this flow?" has a number.
- **Draft → review → fix:** a chain of the same or different flows, each with its own check, or one flow with `"mode": "sequential"`.
- **Acceptance against the request** (a gate checks the code, not what was asked for): give the building flow a `check` that runs the build gate, then an independent acceptance flow, and prints its gaps when it fails: `"check": "sh {{skill_dir:tools}}/gate.sh {{path}} && auto accept_change --path {{path}} --model sonnet --max-cost 1 > /dev/null 2>&1 || { cat {{path}}/reviews/acceptance.md; exit 1; }"`. The acceptance flow (a cheap model, its own fresh session) checks the change item by item against the goal, `BRIEF.md` and the design, looks at the screenshots (the build's own check saves them; for a game or UI, under the conditions that matter to it: the season or date, the screen shapes, a slow frame rate), writes `reviews/acceptance.md` with a verdict and specific gaps, and ends with `AUTO_FAILED:` when any gap is left. The builder's retry is told those gaps (the last 2,000 characters of the check's output). For measurable criteria ("no lane straighter than 25 m"), have a link *before* the build write them as tests, and have the builder's check refuse edits to them (`git diff --quiet -- tests/acceptance`), so the builder can't grade itself. The acceptance run is a run of its own: its cost isn't counted against the builder's `--max-cost`, so give it its own.
- **Decisions a person makes between links:** put an approval gate on the investigating (KAT) link. While the chain waits, the person answers its open questions in a file the project keeps (`DECISIONS.md`: each answer with its reason and the design line it rests on), then approves with `auto resume <id> --recheck`; the findings travel on to the next link. The builder's prompt asks it to follow `DECISIONS.md` and report, per decision, where it followed or deviated; reviewers check decisions against the design. A file beats a note here: it is versioned, citable by KAT, and every later link can read it.
- **Wait for something, then act** (CI goes green, a file lands, a service comes back): a timer with a cheap shell probe, `auto deploy_notes --every 5m --times 1 --for 2h --if 'gh run view --json conclusion -q .conclusion | grep -q success' --max-cost 1 --yes`. No agent starts until the probe passes; then the flow runs once.
- **Builders working at the same time:** auto runs one chain link at a time, and `--each` runs one flow per file. To build several parts at once, give each builder its own git worktree (`git worktree add ../wt-ui -b build-ui`, then `auto build --path ../wt-ui`), merge the branches, and run one gate at the end on the merged tree. Don't run them in one tree: a formatter or linter run by one builder rewrites and fails on another's half-finished files, and nothing can tell whose edit broke the gate. (auto can't enforce "you own these paths" either: shell commands such as `cargo fmt` aren't bound by the agents' file permissions.) A shared resource the builders' checks use (game windows, a GPU, a port) is limited in the script that uses it, for example a lock folder taken with `mkdir` and retried, not in every prompt.

**Not built in. Don't fake these; work around them openly:**

- `--each` over a chain: loop over the items in the shell, one chain run per item, each with its own `--tag`.
- Per-unit placeholders such as `{{basename}}` or `{{run_id}}`: only `{{path}}`, `{{files}}`, `{{cwd}}`, `{{flow}}`, `{{skill_dir:…}}` and `--var` values exist. Pass anything else with `--var`.
- A machine-wide limit on how many agents run at once: `--jobs` limits only one run.
- Retrying on a stronger model: `retries` repeats the same agent, and `fallback` switches brands. A custom brand in the config can pin a model.
- Live progress while output is captured (`--json`, `--max-cost`): read the run's history file or the dashboard instead.

If something you need is on that list or has no recipe, tell the user. Don't build a large workaround silently.

## 4. Rules for agents

- **Runs cost money and change files.** A flow starts *another* agent that may edit files. Use `--dry-run` first, and get the user's go-ahead before real runs on many files (`--each` over a big glob) or with `--autonomy full`.
- **Repeated or waiting work goes on a timer, not in your conversation.** Don't `sleep` and re-run a flow, or poll a file, yourself: each look re-reads your whole context. Show the user the timer's `--dry-run` preview, start it with `--yes` only after their go-ahead, then follow it with `auto timer status <flow> --json` or `auto timer wait <id>` (in the background). Stop, pause or resume your own timers from the folder you started them in; never flush timers (that is the user's, at their own terminal or in `auto ui`).
- **Don't start interactive or never-ending commands:**
  - `auto ui` needs a human at the keyboard;
  - `auto dashboard` serves until stopped — tell the user to run it themselves. Only if they ask, use `auto dashboard --background --no-open`: it returns at once, serves for up to 4 hours, and `auto dashboard --stop` ends it;
  - `auto create` asks for approval unless you pass `--yes`;
  - `auto timer wait <id>` blocks until the timer ends, which can be hours: run it as a background command, or add `--next` or `--timeout SECS`.
- **Nesting is limited.** An agent started by auto that runs auto again is one level deeper (`AUTO_DEPTH`). auto refuses beyond 3 levels (`AUTO_MAX_DEPTH`). If you are already running inside an auto flow (`AUTO_FLOW` is set), prefer doing the work yourself over starting another flow. An agent started by auto can't start a timer.
- **Least privilege.** When you write or change a flow, give it the narrowest `tools`, `autonomy`, `allow_commands` and `dirs` that do the job (read-only folders where it only reads). When you run a flow, prefer one that already does; if `auto show <flow>` says *tools: all*, suggest narrowing it to the user. Details, and where the protections end: [docs/guides/safety.md](docs/guides/safety.md).
- **Don't change settings** (`auto config set …`, `auto.config.json`) unless the user asks.
- **Never overwrite** an existing flow, prompt or skill file without the user's approval.

## 5. Create or improve a flow

If no flow fits and the task will be repeated, offer to make one. Write the files yourself — you are already an agent; `auto create` would start another one.

**Where:** the first folder of each kind. `auto list --json` → `home`; folders default to `<home>/flows`, `<home>/prompts` and `<home>/skills`. `auto config get flows_dirs` shows the configured ones; the first wins. `auto new <name>` writes a blank flow and prompt there for you.

**Flow** — `flows/<name>.json` (the file name is the command name):

```json
{
  "description": "One line: what it does and to what",
  "prompts": ["<prompt_name>"],
  "skills": ["<skill-name>"],
  "files": [],
  "vars": { "out": { "required": true, "description": "where to write the result" } },
  "mode": "combined",
  "autonomy": "edits",
  "tools": ["read", "edit"],
  "check": "optional shell command that must pass, e.g. npm test"
}
```

- `mode: "sequential"` runs each prompt as its own pass (draft → review → polish).
- `autonomy`: `plan` (read-only), `edits` (the default), `full` (any tool; avoid).
- `tools`: **always set it, to the least the agent needs.** It is the only tools the flow's agent loads: `read`, `edit`, `shell`, `web`, `agents`, `skills` (the agent CLI's own installed skills; the flow's `skills` arrive either way), `mcp` (its MCP servers). A review needs `["read"]`; a flow that edits files `["read", "edit"]`; add `"shell"` only when the prompt or `allow_commands` runs commands, and `web`, `agents`, `skills` or `mcp` only when the task truly needs them. Without it the agent loads every tool, skill and MCP server it has: more it could misuse, and with Claude Code about 13k more tokens of context on every turn (22k instead of 9k), paid again on each one. In the benchmarks, narrowing cut the cost per run by 21–49% and refused tool calls by about 70%. The flow's agent is told to read and search with its file tools, so a flow that only reads and edits doesn't need `shell`. auto warns when the list leaves out what the flow needs (`shell` for `allow_commands`, `edit` for `outputs` or `must_edit`) and when an agent can't be narrowed (only Claude Code can; others load everything). `auto show <flow>` lists the tools.
- `allow_commands: ["python3 *check.py *"]` lets the agent run specific commands without `full`. Under `edits` every other shell command is refused, because nobody can approve it in a headless run; the prompt lists the allowed ones, so the agent knows before it tries. If the flow's agent needs to run a script, list it here. Keep entries narrow: `git -C * log *`, not `git *` (which also allows `git push`). A command joined with `&&`, `;` or `|` needs every part allowed (read-only ones such as `grep` pass on their own). auto reports refused calls as `denied` in the JSON report.
- `vars`: give a variable that holds a file or folder `"path": true` (it's made absolute and reachable), and one that only looks like a path, such as a git ref (`origin/main`) or `owner/repo`, `"path": false`, so it's passed as written.
- `dirs: ["../logs"]` gives the agent folders outside its work folder (log folders, shared data), for every agent and every link of a chain. Declare the folders a job always needs here, so nobody has to remember to pass them; `--dir` adds more for one run. Root, top-level, home and credential folders (`~/.ssh`, `~/.aws`…) are refused. `{"path": "../data", "read_only": true}` is a folder the agent may only read: Claude Code blocks file edits there and Codex's sandbox keeps it read-only; for Gemini and Copilot auto warns and the agent is only told. Commands in `allow_commands` aren't checked against it (an allowed `git -C *` could still reset it), and auto warns when that applies. `--dry-run` says which.
- `outputs: ["{{out}}"]` makes auto verify the files were produced. Use it whenever the flow creates a file.
- `must_edit: true` makes a run fail when no target file changed. Use it whenever the flow edits its targets in place.
- `retries`, `fallback`, `timeout`, `max_cost` and `workdir` (relative to the auto home) are optional. `"live_notes": false` refuses live notes (`auto note`) for the flow's runs; they are allowed by default.
- For a multi-step job, compose existing flows into a chain (`"chain": ["a", {"flow": "b", "check": "…"}]`) instead of writing one giant flow. Give the producing links `outputs`, and add a link `check` where a bad handover is likely. Validate with `auto show <chain>` and `--dry-run`. Section 3 has recipes for gates, setup and cleanup steps, scoring and blind grading.

**Prompt** — `prompts/<name>.md`:

```markdown
---
description: One line shown in listings
---
Specific instructions for {{path}}: what to change, what to keep, how to report back.
```

Placeholders: `{{path}}` (first target), `{{files}}` (all targets), `{{cwd}}`, `{{flow}}`, `{{<var>}}` (from `--var`), `{{skill_dir:<skill>}}` (a skill's folder). A variable's `default` can use these too, e.g. `"out": {"default": "{{path}}.review.md"}`. Checks can use the same placeholders and get `AUTO_TARGETS`, `AUTO_HOME` and `AUTO_VAR_<NAME>` as environment variables.

**Skill** — `skills/<name>/SKILL.md` (front-matter `name`, `description`; durable conventions, not tasks). Reuse existing prompts and skills when they fit.

**Names:** lowercase letters, digits, `_` or `-`. Flows and prompts usually use `snake_case`, skills `kebab-case`.

**Validate before telling the user it's done:**

```bash
auto show <name>                          # ✓/✗ for every prompt and skill it references
auto <name> --path <sample> --dry-run     # the exact prompt the agent would receive
```

Then give the user the one command that runs it: `auto <name> --path <file>`.

## 6. Hand over work (or take it over)

Running low on context or usage, or the user wants another agent to continue? Hand over with a checked brief instead of a summary in chat:

1. `auto handover new --to <brand>` (or follow `auto handover next` if one is open).
2. Fill **every** section of the brief it names (`.auto/handovers/<id>/brief.md`) from what you know: goal, current state, decisions and dead ends, changed files, open tasks `T1…`, how to verify (with the results you got), running processes, gotchas. An active timer (`auto timer list --json`) keeps running after your session ends: name it in the brief with its id and how to stop it.
3. Start long jobs with `auto handover detach --name N --log F -- <cmd>` so they survive your session.
4. Run `auto handover check` until it passes (released). Then tell the user the handover's short name and what to say: *"Handover amber-otter is released. In the other agent, say: take over amber-otter with auto."* (or run `auto handover --to <brand> --task "<next step>" --json` yourself).

Taking over (the user says *"take over [name] with auto"*): run `auto takeover [name]`. If it lists several handovers, ask the user which one. Then write `acceptance.md` as it says, and `auto handover check` until it passes (accepted). Trust the repository over the brief. Details: [docs/guides/agent-handover.md](docs/guides/agent-handover.md).

Every run auto starts prints its conversation's resume line (`conversation: cd … && claude --resume <id>`); keep it when reporting back.

## 7. Other useful commands

| Command | Use |
|---|---|
| `auto compare <flow> -b claude,codex --path f.md [--judge claude] --json` | Same flow on several agents in separate copies of the files; compare quality, time and cost. Costs one run per agent. |
| `auto export --to claude` | Write flows as the agents' own slash commands and skills. `--check` reports drift. |
| `auto teach --user` | Install an `auto-flows` skill into the agents so they know this format. |
| `auto guide` | Print this guide. |

## Install

If `auto` isn't installed, tell the user. Options:

- **macOS / Linux:** `curl -fsSL https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.sh | sh`
- **Windows:** `irm https://raw.githubusercontent.com/leondavi/auto/main/scripts/install.ps1 | iex`
- **From source:** `cargo install --git https://github.com/leondavi/auto`
- **Inside the auto repository:** run `./auto …` (it builds itself).

More: [README.md](README.md) · [docs/](docs/README.md) · [examples](docs/guides/examples.md) · [benchmarks](docs/benchmarks/README.md).
