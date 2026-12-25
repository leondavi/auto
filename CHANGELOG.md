# Changelog

What changed in each release of auto. Downloads for every version are on the [releases page](https://github.com/leondavi/auto/releases).

## 0.5.4 (2026-12-25)

A review of four parts of auto: flows, timers with KAT findings, the terminal UI, and the dashboard. Each finding was reproduced before it was fixed, and every bug fix has a test. The context benchmark now has 48 runs per way, and the KAT benchmark ran again on this version.

- **Benchmarks.** The [context benchmark](docs/benchmarks/context/README.md) ran repeats 4–8 on 0.5.3, so every way now has 48 runs, as on 0.4.0: a fixer that continues the investigator's conversation costs $0.134 a fix, 25% less than a fresh second agent (21% at 18 runs; 28% on 0.4.0). The [KAT benchmark](docs/benchmarks/kat/README.md) ran again on 0.5.4 (291 runs): KAT findings are still the cheapest hand-off at $0.033 a run, and no KAT investigator needed a retry (2 of 48 on 0.5.3).
- **Flows.**
  - `--each` with no targets, and `--batch` on a flow whose prompt names one file, are refused before the run is recorded, like other mistakes on the command line. They used to leave a failed run in the history.
  - A `--var` given twice keeps its last value whether or not the flow declares it. An undeclared one kept its first value, with a wrong "taken as a path" warning.
  - A run that isn't shown live (an agent or a script reading its output, `--json`, `--each`, `--max-cost`) prints its plan's warnings once, and its report lists them under `warnings`: a placeholder nothing fills, a folder that isn't shared, a target outside the work folder. Before, only `--dry-run` and runs streamed to a terminal showed them, so agents calling auto never saw them.
  - A time limit of 0 is refused: `--timeout 0` on the command line, and a flow with `"timeout": 0`, which doesn't load. Before, every agent step and check was stopped at once, retries included.
  - Cost-cap messages show small amounts with their cents: "$0.0058 spent of the $0.005 cap", not "$0.01 spent of the $0.01 cap".
  - A unit the cost cap stopped before its agent started is resumed as new work, not told "the files may contain its partial changes".
  - The `auto-flows` skill (`auto teach`) points at the report's `id`, the canonical key, not the older `run_id`.
  - `auto resume --recheck` treats a long check output as a run does: the earlier attempt's saved output is removed before the check runs, and a failing recheck's whole output is saved and named under `log`. A passing recheck left the old `.auto-logs` file behind.
- **KAT findings.**
  - A findings block that is almost JSON is read instead of refused: a backslash JSON can't escape (`\d` in a regex, `C:\Users`), a line break typed inside a quote, a comma before a closing bracket, or prose written inside the fence after the JSON. Before, each of these failed the link's attempt and paid for a retry. The notes say what auto repaired. The producing agent is also told how to write a `"` inside a quote.
  - The quote check finds an escaped string in code (`echo "{\"ok\": 1}"`) quoted with plain quotes, a `\b` that JSON turned into a backspace, and a whole-word match that overlaps a partial one (`0 0 0` in `10 0 0 0`).
  - A link with `"session": "continue"` is told every claim the gate demoted, even when the packet was over its budget. Before, the demotions were folded into one line ("7 notes from the gate are not shown here"), and claims the budget cut weren't looked at again.
  - The smallest findings budget is 3 KB. At the 1 KB allowed before, auto's own framing left no room, so every packet was refused and every attempt of the link failed.
  - A quote whose `prefix` didn't stand right before it is no longer reported as "changed: was X, now Y" with an unrelated line when it disappears. It reads "stale, re-verify".
- **Timers.**
  - The preview warns when the lifetime is too short for all the runs at that interval (`--every 1h --times 30` fits 24 runs in the 24-hour maximum). `--dry-run --json` has `slots`.
  - The agent guide checks free slots with `auto timer status --json`, not `auto timer list --json`, which prints every timer's whole record (about 30 times longer with a few ended timers).
  - When the limit is reached, or a stop needs approval, the message no longer suggests that an agent go to another project's folder to stop that project's timer.
- **Dashboard.**
  - Each timer has its own page: what ends it (count, lifetime, cap, failed runs in a row, `--until` and `--if` with the last check and its output), each run with a link and why it failed, its pauses, and the commands that pause, resume or stop it. The list shows a stop or flush that was asked for (*Stopping after its run*) and since when a timer is paused, and says who flushed: a request from the timer's own folder, which needs no person, was called "a person at a terminal".
  - The page no longer shows old numbers as live when the server stops answering without closing the connection (it was suspended, or the computer slept): a request gives up after 15 seconds, and the header says *Not updating* after 25.
  - A background dashboard's footer says when it stops by itself, and once it has, the page says so instead of "not responding".
  - The command that runs a run again keeps its tags (not the `timer:` and `handover:` tags auto adds).
  - An `auto.config.json` that doesn't parse no longer empties the Flows tab: the flows are listed, and the config's error is shown with them.
  - Finished-run notices come once per chain, not once for every link as well.
  - Timers fit a phone screen; on narrow screens the tab bar keeps the current tab in view.
  - Faint text is easier to read (contrast 4.5:1 or more in both themes). A check's command in an error reads as code. A comparison's last column is "Why", not "Notes" (notes are what you send an agent), and the resume variant `--note` "adds a note".
- **`auto ui` fits any screen better.**
  - On a narrow screen a question (export, teach, the dashboard, reset) lost its leftmost buttons, often the one `enter` presses. Buttons now wrap onto more rows, the question shows whole, and on a wide screen it wraps at a readable width.
  - Text boxes count columns, so Chinese, Japanese, Korean and emoji stay inside the box with the cursor in the right place: the setting editor, the Run wizard's fields, the Create tab and the note box.
  - The key reference (`?`) wraps on a narrow screen instead of cutting what each key does, and lists the Create tab's other keys and the folder manager's.
  - Paths in the details (a flow's file, a run's folder, a failed check's saved output) show whole and wrap.
- **`auto ui` loses less.**
  - Coming back from editing `auto.config.json` (`e` on Settings) kept the file and dropped every setting changed in the UI and not saved yet. Both are kept now.
  - `n` on a draft on the Create tab asks before throwing it away; the description stays.
  - A note you back out of (esc, a click outside the box) is there again when you open the box for that run.
  - Pasting works in the chain builder's boxes.
  - `R` resets every setting only on the Settings tab, not from the Create, Prompts, Skills or Brands tabs.
- **New in `auto ui`:** `h` on the Runs tab lists only the runs started in this folder, like `auto runs --here`.
- **Smaller things.** A run under 10 cents isn't listed as $0.00. A missing default agent shows ✗ in the header, so it reads without colour. "Could not open your editor" says to set `$VISUAL` or `$EDITOR`.
- **Terminal output.** `auto show`'s detail lines line up in colour. `auto … 2> log` no longer writes colour codes into the log: colour needs both stdout and stderr to be a terminal. An empty `NO_COLOR` is ignored, as the convention says.

## 0.5.3 (2026-12-24)

Another review release. Eight reviewers went through auto (the run engine, chains and KAT, resume and run history, the agent CLIs, timers and notes, the command line, prompt overhead, and safety with the benchmark harnesses). About sixty findings came out of it. Each one was reproduced before it was fixed, every fix has a test, and the benchmarks were run again on this version.

- **Safer by default.**
  - auto never gives an agent the agent CLIs' own login and settings folders (`~/.claude`, `~/.codex`, `~/.gemini`, `~/.copilot`, `~/.config/github-copilot`) or other credential stores (`~/.cargo`, `~/.config/op`, `~/.local/share/keyrings`, `.netrc`, `.git-credentials`), even if a flow asks for them. An agent with write access to `~/.claude` could add hooks that run in every later session.
  - Claude Code's read-only folders are protected under their real path too, so `/tmp` on macOS and symlinked folders stay read-only. A relative `--home` now gets read-only rules that actually match.
  - Handover: listing the repository itself under "Changed files" no longer passes the "work saved" check. The secret check knows more GitHub, GitLab and Slack token shapes, JWTs, and `token: value` lines. The stop command printed on Windows force-stops the job.
- **Retries and resumes waste less.**
  - When a long check fails, the retry is pointed at the real first error, with the 10 lines after it. Before, it could land on `Compiling thiserror` or a passing test with "error" in its name.
  - A sequential flow's retry starts at the step that failed, or runs only the last step when only the check failed. Before, every step ran again.
  - `auto resume --continue` reopens conversations that the cost cap or a note stopped. It sends only what went wrong and your `--note`, not the whole task again.
  - An agent that hit its account's usage limit hands over to the fallback agent at once instead of retrying.
  - Resumes keep the notes you added to the earlier run. `--recheck` no longer marks units no agent worked on as done. A unit that just finished is saved at once, so Ctrl+C can't lose it and make you pay for it twice.
  - `auto runs` agrees with `auto resume` about which runs can be resumed.
- **Chains and KAT findings.**
  - The quote check no longer accepts part of a word: `WINDOW=6` doesn't match a file that says `WINDOW=60`. It now finds quotes of wrapped comments copied without their `#` or `//`, and code quotes whose `\t` or `\n` JSON turned into real tabs or line breaks.
  - A link with `"session": "continue"` isn't sent again what its conversation already holds: the large-file list, the shell rules, the notes explanation, notes it already had, and the whole findings packet. It gets only what auto's check changed.
  - The next agent is told, right above the claims, to open each quoted line before acting on it. Claims the check demoted are kept ahead of the producer's own guesses when a packet is trimmed. `auto kat show` prints exactly what the next link receives.
  - The large-files hint lists only large targets when you pass files, and never binaries or gitignored files.
- **Agent CLIs.**
  - Token counts for Claude Code include its subagents. They were missing, so totals were up to 40% short (cost was always right). A step that continues a conversation counts only the tokens it added.
  - When background work makes Claude take another turn, auto reads the whole reply, so an `AUTO_FAILED` line or a findings block in an earlier turn isn't missed.
  - A flow's `extra_args` and the arguments after `--` go only to the flow's own agent, so a fallback such as Gemini no longer fails on a Claude-only flag like `--effort`.
  - `auto handover --source claude:<id>` gets its handover skill into the resumed conversation. Before, Claude kept the conversation's original system prompt and dropped it.
  - Claude output from `--verbose` (a JSON array) is read correctly.
  - Runs whose output is piped or read by a script no longer stream, so cost, errors and refused tools are reported for them too.
- **The command line catches more mistakes.**
  - `--dry-run` previews `--each` and `--batch` runs the way they'll really run: how many agents, the first one's own prompt and checks, and the same refusals. `--dry-run --json` shows the exact prompt sent.
  - auto warns when a prompt written for one file would run over many without `--each`. Long target lists in a prompt stop at 50 names, with the rest in `$AUTO_TARGETS_FILE`.
  - Typos are named with a "did you mean": a misspelt `--var`, an unknown key in `auto.config.json`, a wrong key in a chain link (which says which link).
  - `auto show` and `--dry-run` warn about a flow that can edit files but has nothing to check its work. `auto new` adds `"must_edit": true`.
  - `auto compare` respects `--max-cost` and the flow's `max_cost`, and has `--dry-run`. New: `auto scan --json`, and `auto runs --tag/--flow`.
  - `--json` output is compact when a program reads it and indented in a terminal. The keys are unchanged, so agents spend fewer tokens on the same data.
  - `auto guide` links point at this version's docs on GitHub, so they work from an installed binary.
- **Timers:**
  - Small spends read "$0.0046 of $2", not "$0.00 of $2", in the terminal and the dashboard. A spend is marked "(partial)" only when an agent ran without reporting its cost.
  - A timer whose last run fails at its cost cap says it ended on the cap. Pausing during an `--if` check no longer counts the tick twice. Upgrading auto on Linux while a timer runs no longer breaks it.
  - A timer with `--if` whose runs end up far apart uses the hour-long prompt cache.
  - Starting a timer with `--json` prints its short summary, and `auto timer wait --json` doesn't repeat the newest run.
  - The agents' limit of 10 notes is counted under the notes lock.
- **Benchmarks.** The automation harness retries a refused chain resume with `--as-is` again. The KAT "stale" arms now really test findings that went stale. The timers harness no longer counts cache reads twice. Every harness finds transcripts under `$CLAUDE_CONFIG_DIR`. The prose investigators reply in one line after writing `findings.md`. The [benchmarks](docs/benchmarks/README.md) were run again on 0.5.3.

## 0.5.2 (2026-12-24)

A review release. Seven reviews went through auto (the run engine, chains and KAT, run history, the agent CLIs, the dashboard and timers, the command line, and portability), and every confirmed finding is fixed here, with a test. Also: a friendlier `auto ui`, and clearer guidance for agents, tested on a fresh agent using auto.

- **`auto ui` is friendlier.**
  - **New users get a welcome.** With no flows yet, the details pane explains what a flow is and offers one key for each next step: `n` describes one, `i` adds three starter flows.
  - **The bottom bar shows only the keys that work right now.** Notifications float in a box instead of covering the keys, and errors stay on screen longer.
  - **Run state is visible.** Each flow shows how its last run went ("✗ 4 min ago"), and running work has a spinner.
  - **Easier to find your way.** Help (`?`) starts with the current tab's keys. Esc backs out and never quits. The header says "read-only", "may edit" or "full access".
  - **It fits any terminal.** Below 70 columns the panes stack, and a too-small window gets a notice instead of a squeezed screen.
  - **More robust display.** `NO_COLOR` is respected, wide characters (CJK, emoji) are cut with an ellipsis, and the composed-prompt preview no longer re-plans the flow on every frame (it froze the UI on large folders).
- **Agents are guided better.** The agent guide (`auto guide`) and the skill `auto teach` installs gain a "pick the part" table and a list of mistakes agents make. The list comes from trials of a fresh agent using auto:
  - resume a failed run instead of starting over, and ask before moving to a costlier agent;
  - write a handover brief yourself with `auto handover new`;
  - for review → approve → fix, use one chain with an approval gate.

  The guide is a sixth shorter, so it loads whole in one tool result. `auto create` keeps a draft's `allow_commands`, `outputs`, `must_edit` and `vars`.
- **New: `auto runs`, and one JSON contract.** `auto runs [--here] [--status S] [--limit N] [--json]` lists run history with ids and the command that resumes each failed run. With `--json`:
  - every error prints one `{"kind":"error","error":…,"hint":…}` object on stdout. Exit codes are unchanged, and now listed in one table in the [CLI reference](docs/technical/cli-reference.md);
  - outputs that had no `kind` now have one;
  - `auto resume <id> --dry-run --json` prints what is kept and what runs again (`kind: "resume_dry_run"`);
  - the first-run welcome no longer lands on stdout, and nothing creates `~/.auto`.

  A broken flow file is reported with its parse error instead of "no flow named". `auto new` and `auto create` refuse names that shadow commands. Problems with the command line itself (no target, a missing `--var`, a glob that matched nothing) are refused before a run is recorded. Commands that would wait for a person (`auto dashboard`, `auto handover --to` without `--task`, `auto create` without `--yes`) refuse when there is no terminal, before anything is paid.
- **Cost caps hold.**
  - A Claude step that timed out or was stopped before reporting its cost is now charged the cap it was given, so each retry no longer gets the whole cap again.
  - A chain link runs under the lower of its own `max_cost` and what is left of the chain's cap. Without `--max-cost`, a chain's cap is the sum of its links' caps. Before, the cheapest link's cap limited every link.
- **Fixed: a flow's `model` was sent to every fallback agent.** `"model": "opus"` started Gemini and Codex with `--model opus`, so the fallback failed exactly when it was needed. A flow's model now applies to its own agent, and the others use their own.
- **Fixed: agents kept running after the terminal closed.** SIGHUP and SIGQUIT now stop them as Ctrl+C does. Background helpers an agent leaves behind are stopped when it exits: no 5-second wait, and no stray output in its reply. A step can no longer hang past `--timeout` on a prompt the agent didn't read.
- **Fixed: a chain's `--check` judged the last link's input files, not what it produced.**
  - It now runs on what the last link hands over, and a failure can be fixed and rechecked.
  - `--recheck` also accepts a link that failed only its own flow check or KAT gate.
  - `auto handover --to` respects the nesting limit.
  - Resuming a chain checks its options before restoring any file.
- **Run history:**
  - A bare `auto resume` skips runs in which no agent started.
  - Pruning keeps runs in progress and recent failed runs you can still resume, and removes a chain's links with it.
  - JSON files in a `runs/` folder that aren't run records no longer show up as runs.
  - `auto note` says when a note can't arrive, and a run's summary counts notes that weren't delivered. `auto note` and `auto resume` use the same folder rule.
  - The config is saved atomically, and `auto ui` keeps changes made elsewhere when it saves.
- **Agent CLIs:**
  - Gemini's refusal to run in an untrusted folder is explained and not retried; the fallback agent runs.
  - A Claude run that ends with an error but exit code 0 fails the step.
  - Custom agents are checked when the config loads, and one named like a built-in replaces it whatever the case.
  - Gemini's thinking tokens are counted, and Copilot runs with `-s`.
  - [Safety](docs/guides/safety.md) explains how an agent CLI's own settings can widen what auto allows, and the dry run warns when the work folder's `.claude/settings.json` does.
- **Checks show their output in the order it was printed.** stdout and stderr are merged, so a failing test isn't hidden behind compiler warnings. Checks share `--timeout`, which is now documented. Files skipped in dependency or build folders are always reported.
- **Dashboard and timers:**
  - The dashboard refuses requests from other websites (Fetch Metadata), and a slow client can't hold a connection past its deadline.
  - A closed timer can't be started again.
  - A flow that changes while you read a timer's preview isn't started.
  - Resuming a timer a person paused needs a person.
  - The flow lock follows links in skill folders.
- **Windows:**
  - The home folder is `%USERPROFILE%`, and the credential guards check it and `HOME`.
  - Path checks ignore case.
  - A `%` in a check's placeholder values is refused, since `cmd` would expand it.
- **Installing:**
  - `install.sh` and `install.ps1` verify the release's `SHA256SUMS`.
  - The GitHub Action installs the version it is pinned to (`leondavi/auto@v0.5.2` installs v0.5.2), and says plainly that it runs on Linux and macOS.
  - Releases are built only from version tags, after tests pass on all three systems.
  - The binary is a quarter smaller.

## 0.5.1 (2026-12-22)

Fixes to timers from a review after 0.5.0, and a clearer limit on how many timers run at once.

- **The limit is 5 timers for all your projects together, and auto now says so.** Timers are counted in your run-history folder, which every project shares (unless `AUTO_HISTORY_DIR` points elsewhere), so another project's timers can fill the slots. When all 5 are taken, the refusal names that folder and lists each active timer with its project folder, and says how to free one. The preview shows how many are in use, and `auto timer list --json` and `auto timer status --json` give `slots` (`active`, `max_active`, `history_dir`), so an agent can check before it starts one. The docs, the agent guide and the `auto teach` skill say it too.
- **Fixed: a stopped timer left its `--if` or `--until` command running.** A stop, a flush, the end of the lifetime or a closed record during a check ended the timer but not the command, which then ran on past its 60-second limit (a hung `curl` or `gh … --watch` would never end). The command, and what it started, is now stopped with the timer.
- **Fixed: timers started at the same moment could pass the limit.** Eight timers started in parallel all started. Counting the active timers and writing the new one now happen under one lock (one left by a crashed start is taken over after 30 seconds), so at most 5 start.
- **Fixed on Windows: a mistyped `--if` or `--until` command wasn't caught.** `cmd` reports an unknown command as exit 9009 ("is not recognized"), which now ends the timer with an error, as a missing command already did on macOS and Linux.

## 0.5.0 (2026-12-22)

Timers: repeated work without an agent waiting. An agent that has to check something again and again (an inbox, a CI run, a log) used to keep the loop in its own conversation and re-read all of it on every check. Now it hands the loop to auto, which runs the flow, checks it, waits and runs it again, within limits a person approved once. In a new [timer benchmark](docs/benchmarks/timers/README.md), the main agent made 7–9 turns instead of 17–31 and re-read about 95k tokens instead of 314–372k, and mid-session the timers were the cheapest way per job. In a fresh, small session the agent's own loop was still cheapest. Over 30 and 60 minutes (checks every 5 and 10 minutes) every agent kept checking on schedule and the agent's own loop stayed the cheapest with a small context, while the timers still cut the main agent's turns by about a third and what it re-read by a third to a half.

- **New: timers.** `auto <flow> --every 15m --times 8 --max-cost 2` runs a flow again and again in a background auto process. A timer always has a count (`--times`, default 1, at most 100), a lifetime (`--for`, at most 24h), one cap for all its runs (`--max-cost`, required) and a limit on failed runs in a row (`--max-failures`, default 2). `--until CMD` ends it early when the command passes; `--if CMD` skips a tick (no agent starts, and nothing is spent) unless the command passes; `--delay` sets the first run later. Each run is an ordinary run tagged `timer:<id>`, with its checks, retries, KAT findings, history and `auto resume`. A person approves a timer before it starts: in a terminal, or `--yes` after the `--dry-run` preview, which shows the runs, the worst-case cost, each agent's autonomy and tools, and warnings. A flow with `full` autonomy, or arguments for the agent CLI after `--`, needs a person at a terminal. A `--if` or `--until` command that can't run (a typo) ends the timer with an error instead of failing quietly, and `--every` with a single run is refused with what to add. Runs at least 4.5 minutes apart ask Claude Code for its one-hour prompt cache (unless you chose one), so each tick reads the shared start of the conversation instead of writing it again. The flow is locked: if what its name resolves to, its prompts, its skills or the config change, the timer ends instead of running what nobody approved. It never survives a restart, and an agent started by auto can't start one. See [Timers](docs/guides/timers.md).
- **New: `auto timer list|status|show|wait|pause|resume|stop|flush`.** `auto timer status <flow> --json` tells an agent how its timers are doing: runs done, passed, failed, timed out and left, time and money left, the next run, and whether a timer was paused, stopped or flushed, when and by whom. `wait` returns when a timer ends, or with `--next --after N` after a run the agent hasn't seen, so none is missed between two waits (exit 0 passed, 1 failed, 3 ended); each run keeps its agent's last reply and the path to its full record. Every command prints the same summary shape; `show` prints the whole record. `pause` holds a timer (a run in progress finishes; the lifetime keeps counting) and `resume` lets it go on. Stopping, pausing or resuming a timer from its own folder needs no approval; from anywhere else, a person confirms. `flush` stops every active timer and needs a person at a terminal or in `auto ui`; flushed timers stay listed as flushed, so an agent can tell what happened.
- **Timers on the dashboard and in `auto ui`.** The dashboard has a **Timers** tab (`6`): every timer with its state, runs and skipped ticks, schedule, spend against its cap, next run or why it ended, and recent flushes; click one for its runs. In `auto ui`, `t` on the Runs tab lists timers: `p` pauses or resumes one, `x` stops it (after its run, or now) and `F` flushes active timers (this folder's, or all).
- **Agents are taught to hand repeated work to a timer.** The agent guide (`auto guide`), the skill `auto teach` installs and the format `auto create` drafts with now say: write the flow for one pass, show the user the timer's `--dry-run`, start it with `--yes` only after their go-ahead, follow it with `auto timer status --json` or `auto timer wait`, and never flush timers. A handover brief names the timers still running.
- **New benchmark: timers.** A support inbox where six tickets arrive over 12 minutes, kept by an auto timer (with and without `--if`), by the agent's own loop (alone or calling auto), or by subagents, on Claude Haiku at low effort. Every way triaged 6 of 6. With about 20k tokens of earlier context, cost per job: timer with `--if` $0.017, timer $0.0195, agent loop $0.0196, agent loop calling auto $0.021, subagents $0.0235. With a fresh context the agent's own loop was cheapest ($0.007, against $0.0087 for the timer with `--if`). Over longer intervals (every 5 and 10 minutes, for 30 and 60 minutes) every arm triaged 6 of 6, no agent quit early or skipped a check, and with a fresh context the agent's own loop stayed cheapest ($0.006 and $0.008 per job, against $0.0096 and $0.0122 for the timer with `--if`, which made 10–14 main-agent turns against 17–20). 60 runs in all. See [the timer benchmark](docs/benchmarks/timers/README.md).
- **A bare `auto resume` and `auto note` leave timer runs out,** since the timer decides what runs next. Pass a run's id to resume it or send it a note.

## 0.4.0 (2026-12-17)

Cheaper everyday work: where the benchmarks showed auto paying more than one agent alone, for the same result. Every benchmark was rerun on this version (991 runs: [work](docs/benchmarks/work/README.md), [context](docs/benchmarks/context/README.md), [KAT](docs/benchmarks/kat/README.md), [automation](docs/benchmarks/automation/README.md)). Every way of working with auto got about a quarter cheaper. A fixer that continues the investigator's conversation costs 28% less than a fresh agent, and `--batch 10` costs 57% less than one agent per file. A small job is still cheapest with one agent alone.

- **New: a chain link can continue the previous link's conversation.** `{"flow": "fix", "session": "continue"}` gives the fix link's agent the investigator's conversation (Claude Code: a fork of it) instead of a new agent that loads its tools and reads the same code again. It continues only with the same agent, model and tools (links that differ only by `edit` qualify); otherwise the link starts a new conversation and auto says why, in the dry run and when the link starts. The handover is still checked, and the link is charged only what it added. See [Continuing the conversation](docs/guides/chains.md#continuing-the-conversation).
- **Claude Code steps use the 5-minute prompt cache.** A Claude subscription caches a `claude -p` conversation for an hour, and an hour's cache writes cost 1.6 times as much, while one step's calls come seconds apart. auto now starts Claude Code with `CLAUDE_CODE_PROMPT_CACHE_TTL=5m` (shown in `--dry-run`), unless you chose a lifetime already: that variable where auto runs, or `promptCacheTtl` in Claude Code's user or project settings (set either to `1h` to keep the hour). A step that waits more than five minutes between calls (a long check before an in-conversation retry, say) writes its context to the cache again. Other agents are unchanged.
- **New: `--batch N`.** Like `--each`, with up to N files per agent instead of one: for many small files, a few agents each started once cost less than one agent per file. The flow must name its files with `{{files}}`; one that uses `{{path}}` (in its prompt, outputs, check or `--check`) is refused, since it would work on the first file of each group only.
- **A retry sees all of a long failing check.** A retry was shown the last 2,000 characters of a failing check, so a compiler's first error at the top of a long log was lost, and an agent without a shell couldn't run the check again to see it. Now, when the output is longer, the retry is also told its size, the first line that reports a failure, and where the whole output is saved: `.auto-logs/<flow>-<unit>.log` in the work folder (git-ignored), to search or read in parts. It is removed before the next check runs, so a check that searches the folder never finds it; a unit that fails for good keeps its last one. The check report gains `size`, `first_failure` and `log`.
- **The dashboard shows chains as a pipeline, and their findings.** A chain's page draws its links with each one's agent, model, time and cost, what passed between them, and one thread across links that continued a conversation. A new **Findings** tab follows each KAT packet from link to link: the gate's verdict, its size against its budget, claims kept and dropped, quotes verified and not found, and where it was delivered; a packet opens with its claims and quotes, and **Look again now** re-checks them as `auto kat show` does. Also new: **compare two runs** (`x`), the prompt cache and cost by agent on a run's page, a failed check's first failure and saved log, why each retry or fallback happened, batches, read-only folder changes, why attempts failed and spend by flow on the Overview, a tokens and success chart over 14 or 30 days, and issue, cost and day filters in Runs. See [The dashboard](docs/guides/dashboard.md).
- **`auto ui`: what the terminal can do, the UI can now do too.**
  - **A Runs tab** (`2`) lists every recorded run, newest first, with what it did and cost: its files or links and why the failed ones failed, a failed check's first failure and saved output (`e` opens it), refused tool calls, and the cost, marked partial when an agent reports none. `enter` continues a run that failed; `n` adds a live note to a run in progress (soft, `now` or `hard`, as `auto note`).
  - **The Run wizard** has the model, files per agent (`--batch`, offered when the flow's prompts name every file) and, under *More options*, retries, fallback agents, a timeout, an extra check and folders (`--dir`, `--read-dir`). Its review shows the warnings `--dry-run` gives (a chain's too) and scrolls.
  - **The chain builder** sets a link's conversation (`s`, `"session": "continue"`) and findings (`f`, `"kat"`).
  - **`t` on the Brands tab** teaches your agents to write flows (`auto teach`). A flow's details list what its agent can't do of what it asks, as `auto show` does.
  - **A calmer look** in the Aurora palette: a one-row header, a tab bar and status bar that fit 80×24, a grouped key reference that scrolls, and empty lists that say how to fill them.

## 0.3.9 (2026-12-16)

Fixes from a full review of the engine and from ten field reports by agents that used auto with Copilot CLI and with chains. Each report was checked against the code first. All ten were real, in whole or in part. Every benchmark was rerun on this version (693 runs: [work](docs/benchmarks/work/README.md), [context](docs/benchmarks/context/README.md), [KAT](docs/benchmarks/kat/README.md), [automation](docs/benchmarks/automation/README.md)), with the results in each benchmark's README, the README and the website.

**From the field reports**

- **Fixed: a chain killed during its first link couldn't be resumed.** A chain whose process was killed (a closed terminal, a crash, a tool's timeout) while link 1 ran had recorded no inputs for that link, so `auto resume` stopped with "needs a target" and refused `--path`. Each link now records its inputs and run id before its agent starts, and a resume at link 1 falls back to the chain's recorded `--path`. A chain that failed in the ordinary way always resumed.
- **Fixed: a chain's placeholders reached its links unfilled.** A chain's own variable defaults and a link's `vars` were passed on as if typed with `--var`, so `{{cwd}}/report.md` stayed literal: one flow's check wrote into a folder named `{{cwd}}`. They are now filled in per link exactly like a flow's own defaults (`{{path}}` is that link's input). A `--var` is still used as written. A placeholder left in a path (an output, a folder, a path variable) now stops the run, and one in a check is warned about (`{{.State}}` in a `docker --format` is fine). A flow that uses `{{path}}` outside its prompts (an output, a check, a default) now asks for a target instead of using an empty path.
- **Fixed: Copilot command rules that never matched.** Copilot CLI names a command by its program, or for 25 tools (`git`, `npm`, `npx`, `cargo`, `poetry`, `mix`, `swift`…) by the program and the next word, and matches rules exactly, with no globs. auto turned `git *` into `shell(git)`, which matches no `git status`, and `npx vitest *` into `shell(npx)`. Now `git *` is `shell(git:*)`, `npx vitest *` is `shell(npx vitest)`, and an entry Copilot can only allow more widely (`python -m pytest *` → every `python` command), or not at all (`*check.sh *`), is warned about before the run. Gemini's rules keep every literal word (`git status*` → `run_shell_command(git status)`, no longer every `git` command).
- **New: read-only folders are checked after each step.** Where the agent's CLI can't keep a read-only folder read-only (Copilot and Gemini under `edits`, custom agents, Claude Code under `full` or with allowed commands that could reach it, Codex outside its sandbox), auto records the folder before the unit (file sizes and times, nothing read) and fails the step if anything in it changed: `read-only folder changed: <folder> (2 files: …) — <agent> can't keep it read-only, so auto checked it after the step`. No retry and no fallback follow, since another try can't undo it. The changed files are listed under `read_only_changed`. This covers a KAT packet's folder too.
- **Clearer: costs an agent doesn't report.** Only Claude Code reports a cost. With `--max-cost` or `max_cost` set, the dry run, `auto show` and the start of the run now say `--max-cost can't count copilot's steps (it reports no cost); they run uncapped`, where before a warning came only after the first paid step. A total that leaves out such steps is marked `(partial: copilot reports no cost)` (`totals.cost_partial`), and each step records the `model` it ran with.
- **A reviewer's must-fix list survives trimming.** Over its budget, a KAT packet used to keep only its first claim before giving up the first three hypotheses and where-to-look entries. Now the first three claims outlast those leads, and when any claim is cut auto warns in the terminal, naming how many and where the whole packet is (`claims_dropped` in the link's findings record).
- **Refused tool calls are counted.** `totals.refused` (calls refused for want of an approval) and `totals.refused_units` appear in the report, the terminal summary (`2 of 2 ok · 3 tool calls refused (in 1 of 2 runs)`), the Markdown summary, and the dashboard: a badge on the run, on each step, and a "Refused" share per flow.
- **What each agent can't do, before a paid run.** `--dry-run` (text and JSON), `auto show` (a Warnings section, `"warnings"` in `--json`) and the start of a run list the gaps between the flow and its agent: command rules it widens or can't match, read-only folders it can't enforce, a cost cap it can't count, `tools` it can't narrow, a custom agent under `plan`, and a `plan` flow that must write files. A dry run names a fallback agent's gaps too.
- **Output folders are created for the agent.** A declared output's missing parent folders inside the work folder are now created before the step (only ever on a real run), since Copilot CLI's file tool can't make a folder and an agent without a shell has no `mkdir`.
- **One report shape for flows and chains.** Both reports now carry `kind`, `id`, `status` (`done` or `error`, as in the run history), `ok`, `reason`, `resume` and `totals`. `run_id` and `chain_id` stay. A chain link's embedded flow report has its own `id`.

**From the review**

- **Fixed: "changed nothing" missed some edits,** so a KAT packet could travel past a link that changed files: edits to an untracked file, and any edit in a repository with no commits yet.
- **Fixed: the work folder wasn't checked against the folder rules.** `"workdir": "~"`, `"/"`, or running a flow from your home folder gave the agent all of it. auto now stops: `won't run the agent in <dir> … — cd into a project folder first`.
- **Skill folders are read-only to the agent** (an edit deny rule for Claude Code, no writable `--add-dir` for Codex). A skill inside the work folder is left as it was.
- **Unknown flow keys are named.** A typo such as `"tool"` or `"max_costs"` used to be ignored silently, so a restriction failed open. auto now warns, with the nearest key it knows.
- **Fixed: `auto resume` with no id could pick a run from another project.** It now looks only at runs started in this folder (or inside it), and lists the others with their ids. A resume `--note` now reaches the link the resume starts at, a resumed chain keeps its flow's `live_notes: false`, and `--recheck` no longer carries a chain past a KAT link whose findings were refused.
- **Fixed: resuming.** Two resumes of one run could both get past a stale lock; a missing history folder made locking fail; a process id reused by another program after a crash could block a resume; and `--continue` could reopen a conversation the agent's CLI never saved (after a timeout).
- **Fixed: a continued conversation could be charged twice** after a step that printed no cost (stopped by a hard note, or timed out), which could stop a run at `--max-cost` early.
- **Fixed: a timeout in a streamed run left the agent's tools running** (a build, a test run). The agent's CLI is now asked to stop first, so it ends what it started.
- **Fixed: fingerprinting could hang** on a link to `/dev/zero` or a named pipe in a target folder.
- **Fixed: `auto export`.** `--force` could write a project's skill through an old `--link` symlink into another skill's source, and `--check` wrote binary skill files.
- **Fixed: a target pattern went into hidden and dependency folders.** `--each '**/*.py'` started one paid agent per file of a `.venv`, and `node_modules` or `target` counted too. A pattern now skips hidden folders and `node_modules`, `target`, `venv` and `__pycache__` unless it names them, and a folder it can't read is skipped with a warning instead of stopping the run.
- **Fixed: `must_edit` missed edits in folders of more than 20,000 files,** failing the step ("no target file was changed") and paying for every retry. Files past the first 20,000 are now compared by size and modification time.
- **Faster KAT checks on large files.** The gate reads each cited file once, however many quotes cite it (100 quotes on an 8 MB log: 4.4 s before). A quote past the first 8 MB of a file is now refused with that reason, not "not in the file".
- **A long target list goes in a file.** Past 64 KB, `AUTO_TARGETS` holds the first targets that fit and `AUTO_TARGETS_FILE` names a file with all of them, so a run over thousands of files can still start its agent (one environment string is capped at 128 KB on Linux).
- **Fixed: `AUTO_FAILED: none` failed a step that succeeded.** An agent (Haiku, now and then) that ends with "AUTO_FAILED: none — the fix was made" is saying it did not fail; auto took it as a failure and paid for a retry. A reason of `none`, `n/a`, `nothing` or `no failure` now counts as no failure.
- **Smaller fixes:** `auto config set brands.Claude.model …` (any case) now takes effect; `auto create` refuses a drafted flow that wouldn't load (an unknown `autonomy`, say) and strips escape codes from its preview; the UI's Run wizard shows the model a run will really use; a retry after refused KAT findings goes back into its conversation even when a note had stopped a step.

## 0.3.8 (2026-12-15)

Agents are told which files are large, two new kinds of benchmark, and every benchmark rerun on this version.

- **The prompt names the work folder's large files.** Each agent's prompt now lists the largest files in its work folder (32 KB or more, up to eight, with their sizes) and asks it to search them or read only the lines it needs. An agent that starts with `ls -R` sees names, not sizes: in the context benchmark on 0.3.7, investigators read a 142 KB log whole in 3 of 6 runs of one task, about $0.19 each time, despite the general advice. With the sizes named, 12 of 12 runs searched it instead, and that task's KAT chain cost half as much ($0.299 → $0.152). Hidden, dependency and build folders are skipped, and the scan is bounded.
- **New benchmarks: long jobs and recovering broken work.** The work benchmark gains two long jobs of many parts ([Part 2b](docs/benchmarks/work/README.md)): ten bugs in ten modules and twelve contracts against a policy. Doing every part itself, the main agent filled its context (108–128k tokens, compacting in nearly every run) and got full marks in 11 of 20 runs; handing the parts to auto kept it at 18–25k tokens with full marks in 20 of 20. A new [automation benchmark](docs/benchmarks/automation/README.md) breaks a 12-file batch (a cost cap) and a three-link chain (an outage) and measures recovery: `auto resume` cost a third to a fifth of starting over, and less than an agent redoing the work.
- **Every benchmark rerun on 0.3.8:** context, KAT, work (all three parts) and automation, with the results in each benchmark's README, the README and the website.

## 0.3.7 (2026-12-15)

Fixes from a review of the 0.3.4–0.3.6 engine changes.

- **Fixed: a KAT packet could pass a link that had edited files.** A link counted as "changed nothing" when its own target files were unchanged, but from the second link on those are only what it was handed: a fixer handed `findings.md` could edit the code and still pass the investigator's packet on, told "the links since then changed none of their files". Now a packet passes only a link that changed nothing in its git working tree either; outside git, only a `plan` link. A link's own declared outputs and auto's files (its home and run history, when inside the repository) don't count as changes, so a reviewer that writes `review.md` still passes the packet on.
- **Fixed: a step stopped at the cost cap could end a run with money left,** and then let a retry or another agent run without a cap inside its step. The cap given to Claude Code is rounded up, a stopped step goes on while money is left (at most three times in one step), and one that can't go on stops the run.
- **Fixed: the investigator's instructions described the old trim order;** `--dry-run` showed one KAT packet where a link can receive several; `auto resume --continue` after a hard note reopened the original conversation instead of the copy holding the later work; a resumed step that reports less than auto had counted is charged its whole cost, never nothing.
- **Shared tool definitions count only Claude Code links,** so a link on another agent doesn't widen the tools a Claude Code link loads.

## 0.3.6 (2026-12-15)

A stronger chain from source to download, and benchmark results that are easier to read. The program itself is unchanged from 0.3.5.

- **Workflow actions pinned to commit SHAs.** `release.yml` and `ci.yml` name every action by its full commit SHA (the version in a comment beside it), so a moved tag can't change what builds and attests a release. `dtolnay/rust-toolchain` is told `toolchain: stable` explicitly, since a SHA no longer names the toolchain.
- **The benchmark chart shows every round** of the context benchmark, drawn by `scripts/make_benchmark_chart.py` from the benchmark READMEs' numbers.
- **A clearer benchmarks page on the website:** a guide to the three benchmarks and the question each answers, where auto helps and why, a section menu, and charts for retries and for findings passed on past a reviewer.

## 0.3.5 (2026-12-15)

A cost-accounting fix found by measuring 0.3.4's retries, the measurements themselves, and verifiable downloads.

- **Fixed: a continued conversation was charged for the one it continued.** Claude Code reports a resumed conversation's cost including the conversation it resumed, so auto counted the earlier cost again on every step that continued a conversation: a retry (in 0.3.4 every retry by the same agent does), a step continued after a hard note or a raised cost cap, a KAT findings retry, and `auto resume --continue`. Run totals were too high and `--max-cost` could stop a run early. Each step is now charged only what it added; the conversation's reported total is kept as the step's `session_cost_usd`. Token counts were always the step's own.
- **Measured: retries and KAT packets past a reviewer.** 66 more context-benchmark runs ([results](docs/benchmarks/context/README.md)). With an acceptance check that fails the first attempt, retries that continue the conversation passed 15 of 15 runs and cost 38% less than retries that start over (`"retry": "fresh"`), which passed 13 of 15: both failures were a fresh retry undoing what the attempt before it had fixed. In investigate → review → fix chains, passing the investigator's packet on to the fixer cost 4% more and changed no result (18 of 18 either way), because each reviewer's own packet already carried forward what mattered.
- **Verifiable downloads.** The release workflow signs a build-provenance attestation for every file (`actions/attest-build-provenance`), so `gh attestation verify <file> --repo leondavi/auto` proves a download was built by this repository's release workflow from the tagged commit. Releases before 0.3.5 have `SHA256SUMS` only. See [Checking a download](docs/guides/safety.md#checking-a-download).

## 0.3.4 (2026-12-15)

Engine fixes from a review of why auto's chains cost more than a Claude Code subagent, and a new look. The context benchmark was rerun with them: the KAT chain now costs what a subagent costs, $0.235 a run against $0.231 (was $0.288), and passed all 18 runs ([results](docs/benchmarks/context/README.md)).

- **Retries continue the failed attempt's conversation.** A retry by the same agent goes back into that conversation and is sent only what went wrong (the failing check's output, a missing output, the agent's own reason), so it keeps what it already read and tried instead of paying to read the task and the code again. Claude Code resumes into a copy (`--fork-session`); Gemini CLI, Copilot CLI and Codex continue the conversation itself. A fallback agent, a custom agent, a multi-step `sequential` flow, or an agent whose CLI crashed or timed out (it may have saved no conversation) starts fresh, as before. New flow key `"retry": "fresh"` always starts fresh.
- **KAT findings travel past links that change nothing.** A packet used to reach only the next link, so in `investigate → review → fix` the fixer never saw the investigator's findings without an extra consolidating link. Now packets go on through every link that changed none of its files, oldest first, each titled with the link that made it. A link that changes files still stops the packets made before it, and every delivery is looked at again.
- **Trimming keeps the leads.** Over budget, a packet's first three hypotheses and where-to-look entries now outlast every claim but the first: in the context benchmark they were what got the fixer to act on a fault the investigator only suspected. A list cut to 20 items now names what it lost.
- **Chain links share Claude Code's tool definitions.** Links whose tools differ only by `edit` load the same tools, the edit tools refused by an `Edit(//**)` rule (a bare `--disallowedTools Edit` removes them from the context, which defeats the point). The next link reads the start of its context from the prompt cache instead of writing it again: in the benchmark the KAT fixer's first call wrote 2.9k tokens instead of 4.6k.
- **Shell guidance fits the agent.** An agent without a shell (Claude Code with `tools` that leave out `shell`) no longer gets the paragraph about which commands work, about 180 tokens on every turn. Agents with one are told not to read a large file whole: on one task, every chain investigator had read a 46 KB log in one call, about half of what the KAT chain cost more than a subagent.
- **Cost caps hold inside a step.** Claude Code is given what is left of `--max-cost` (`--max-budget-usd`) and stops itself there. If you raise the cap at the prompt, the step goes on in the same conversation; without a terminal the run stops with "cost limit reached", as before. Other agents' steps still finish once started.
- **Reports show the prompt cache.** `usage` has `cache_read_tokens` and `cache_write_tokens` (Claude Code both, Codex and Gemini CLI the reads), and the terminal summary prints them. Cache writes are what make a chain cost more than one agent; until now only the transcripts showed them.

A new look: auto's champagne gold becomes **Aurora**, a blue-to-violet palette, across the terminal app (`auto ui`), command output, the web dashboard, the logo and icons, the README and the website.

- **One palette everywhere.** Midnight surfaces, a blue accent (`#60A5FA`) and violet (`#A78BFA`), with a blue-to-violet gradient for the wordmark and highlights. The dashboard's light theme is cool white instead of ivory.
- **Information reads as cyan.** Notes, code and `--dry-run` sections use cyan, so they never look like the accent. Ok, error and warning colours are unchanged.
- **The banner** paints `a u t o` letter by letter from blue to violet.
- **A shorter README.** Tables replace long paragraphs, and the benchmarks section reports results task by task.

## 0.3.3 (2026-12-13)

Least privilege for flow agents ([#29](https://github.com/leondavi/auto/issues/29)), fewer refused commands, and faster runs on large repositories. Both benchmarks were rerun with it.

- **Least privilege: `tools`.** A flow can list the only tools its agent loads: `"tools": ["read", "edit"]`, from `read`, `edit`, `shell`, `web`, `agents`, `skills` (the agent CLI's own installed skills) and `mcp` (its MCP servers). Claude Code then gets `--tools`, `--strict-mcp-config` and `--disable-slash-commands`, so nothing else is loaded or described to the model. That is safer, and cheaper on every turn: in both benchmarks, rerun with narrowed flows, every agent started about 13k tokens lighter (22k → 9k), the fixing agent read about half as much, and costs fell by 21–49% in the main arms ([context](docs/benchmarks/context/README.md), [KAT](docs/benchmarks/kat/README.md)). Other agents have no such setting yet: they load everything, and auto warns. auto also warns when the list leaves out what the flow needs (`shell` for `allow_commands`, `edit` for `outputs` or `must_edit`).
- **Agents are told to use it.** The agent guide (`auto guide`), the drafting prompt behind `auto create`, and the skill `auto teach` installs tell agents to give every flow the narrowest `tools`, `autonomy`, `allow_commands` and `dirs`. `auto new` writes `"tools": ["read", "edit"]`, `auto show` says *tools: all* for a flow that doesn't set it, and the example flows set it. auto's own one-off questions (drafting a flow, judging a comparison) only read.
- **Fewer refused commands.** The headless prompt now names what Claude Code refuses (pipes, `$(…)`, variables, loops, redirects to `/tmp`) and tells the agent to read and search with its file tools. With `read` in `tools`, Claude Code also gets its `Grep` and `Glob` tools. In the context benchmark, refused tool calls fell from 163 to 48.
- **Large files don't slow a run down.** auto fingerprints a run's targets several times (for `must_edit` and chain handovers). Files over 8 MB are now compared by size and modification time instead of being read whole each time: on a 1.1 GB repository, a two-link chain spent 6.5 s doing this.
- **Fixed: a trimmed KAT packet pointed at a file the next agent couldn't open.** The whole packet's folder (that handover's only) is now given to the agent read-only, and the prompt tells it to read the file.

## 0.3.2 (2026-12-06)

Fixes from a field review of a long build with KAT, and from a new benchmark of Opus at its lowest effort.

- **Nothing a trim cuts is lost.** When a KAT packet is over its budget, auto now keeps the whole packet, checked the same way, beside the trimmed one. The next agent is told the `auto kat show` command that prints it, so a cut `shows` note or quote is a lookup away, not a second investigation. It travels through `auto resume` with the packet.
- **Clearer rules for the agent writing findings.** The KAT instructions now:
  - list the size caps (20 items per list, 5 quotes per claim) and the real trim order (the old text said "from the end");
  - separate what a file shows ("the log stops after `swap: waiting`") from a conclusion ("the swap stalled"), which belongs in a hypothesis with a test;
  - say that a quote from a review or earlier findings shows only what that document says.

  The next agent is told the same.
- **The exact prompts, as data: `--dry-run --json`.** A flow or chain run with `--dry-run --json` prints every step's whole prompt and skills text, the command auto would start, and the checks that must pass, as JSON. Before, `--dry-run` printed only a display you had to strip. `agent_start_here.md` now tells agents to run steps with auto rather than paste prompts into their own subagents, and to use this when a step really must run elsewhere.
- **Fixed: work that couldn't be tested was reported as failed.** auto's honest-failure instruction made agents end with `AUTO_FAILED` when a headless run refused their own test command, even after a correct fix. That was 4 of 72 runs in the benchmark below, and it broke two chains. Work that is done but untested is now reported in the reply, not as a failure: testing is what a flow's `check` is for.
- **Clearer: `must_edit` says what it checked.** "no target file was changed (checked: findings.md)". In a chain, a link gets the previous link's `outputs` as its targets, which the old message hid.
- **A new benchmark: [context](docs/benchmarks/context/README.md).** 78 runs with every agent on Opus at low effort and the smallest auto-compact window (100k): one agent alone, a Claude Code subagent, an auto chain with a findings file, and an auto chain with KAT.
  - No run came near the window: the peak was 36.8k tokens, with no compactions.
  - One agent alone was cheapest.
  - On the one long task, with three faults in one report, the KAT chain passed 5 of 6 runs; the prose chain passed 1 of 6. The prose findings named the missed fault every time, but as an aside.
- **Agent guide:**
  - `--check` is how a project adds its own tests to a shared flow or a skill's gate.
  - The acceptance recipe looks at screenshots under the conditions that matter (season, screen shape, frame rate).
  - A shared resource such as game windows is limited in the script that uses it.

## 0.3.1 (2026-12-05)

Fixes and small changes from building a 40,000-line game with auto and KAT, and from two reviews of the code.

- **KAT findings wait at an approval gate.** A KAT link that breaks on its own `check` (a gate waiting for a person to answer its open questions) now keeps its findings. After `auto resume <id> --recheck`, the next link receives them. Before, they were lost. See [Waiting for a person](docs/guides/chains.md#waiting-for-a-person).
- **Open questions are never trimmed before claims.** Over its budget, a packet now drops hypotheses and claims (all but the first) before any open question, and names each question it drops. A dropped question is a decision the next agent makes without knowing it was open.
- **Fixed: evidence in read-only folders.** Quotes from a folder given with `--read-dir` (or `"read_only": true`) were always demoted to hypotheses as "outside the allowed folders". They are checked now.
- **Fixed: a project folder as the target.**
  - With `--path <project>`, a KAT link could cite a file it had just written; now each changed file in the folder counts as its own.
  - `must_edit` no longer counts a build or `git status` as an edit, and no longer misses edits in a large repository. In a git repository, files git ignores are left out; elsewhere, `.git`, `node_modules` and `target`.
  - Resuming a chain whose handed-over folder changed since the handover now stops and says so (pass `--as-is`), instead of quietly continuing on half-edited files.
- **Fixed: retries are judged on the whole unit.** A retry that keeps the previous attempt's edit and only fixes what the check complained about no longer fails with "no target file was changed". An output written by an earlier attempt still counts.
- **Fixed: KAT quotes and freshness.**
  - A quote copied across a blank line is found.
  - A repeated log line whose quoted copy changed is reported as changed, not "moved".
  - A cited file swapped for a link to another file is stale, not read.
  - An `absent` quote in a log that grew past 8 MB is stale, not "holds".
  - Many demoted claims no longer get a packet refused.
  - Packet text is cleaned of terminal escape codes before it is printed.
- **Fixed: allowed commands with environment settings.** `GAME_SMOKE=1 godot *` became `shell(GAME_SMOKE=1)` for Copilot and `run_shell_command(GAME_SMOKE=1)` for Gemini. Now it is `godot`.
- **Smaller fixes and changes:**
  - Skills can name their own folder: `{{skill_dir:<name>}}` is filled in inside skill text, as in prompts and checks.
  - `auto show --json` lists each chain link's `kat`.
  - A retry sees the last 2,000 characters of a failed check's output (was 600).
  - A fallback agent that isn't installed no longer hides why the unit failed.
- **New recipes** in [agent_start_here.md](agent_start_here.md), built from parts auto already has:
  - an independent acceptance check against the request;
  - decisions a person makes between links, kept in `DECISIONS.md`;
  - builders working at the same time, each in its own git worktree.

## 0.3.0 (2026-12-04)

- **Findings that carry their evidence: KAT.** In a chain, the link that investigates can now hand the next link its findings, next to its files, so the next agent doesn't read the same logs again. Turn it on with `"kat": true` on that link.
  - Each claim quotes a file or log line word for word. auto finds every quote in its file before the findings travel, and works out the line numbers itself.
  - A claim auto can't back, or one that cites a file the same link wrote, becomes a hypothesis: kept, but never passed off as fact.
  - When the next link starts, or when you `auto resume` hours later, auto looks again and marks each quote fresh, moved, changed or stale, and says if the repository has new commits.
  - The findings have a size budget (12 KB unless you set `{"max_bytes": N}`). A link asked for findings that writes none, or writes one that is refused, fails that attempt with the reason, so its `retries` and fallback get another try (a retry by the same agent continues its own conversation, so only the block is rewritten, not the investigation); if they run out, the chain breaks there, like a missing output file.
  - `auto kat show` shows what a link handed over, and `auto kat check` tests findings yourself. See [Findings (KAT)](docs/guides/chains.md#findings-kat) and [how it works](docs/architecture/kat.md). In [the benchmark](docs/benchmarks/kat/README.md) (171 runs over six tasks, Claude models) the next agent read about a third less with findings than when it started cold, and a fifth less than with a prose findings file, at about the same cost as working alone (inside one session, a Claude Code subagent saves about as much; KAT is for findings that leave the session); it didn't change success rates, and a planted wrong claim misled a cheap fixer once in 9 runs. Good results and bad are both there.
- **Changed: `--check` now runs in addition to a flow's own `check`.** Before, `--check "…"` (and a chain's final check) replaced the flow's `check`, so the flow's own gate was skipped. Now both run, and the run passes only when both pass. `auto resume --recheck` also runs the flow's own check, for flows and chains. If you used `--check` to stand in for a flow's check, the flow's check now runs too.
- **Flow files say what they are.** New flows start with `"auto": "flow/1"`. `auto new`, `auto create` and the chain builder write it, and the shipped flows carry it. Flows without it load exactly as before. A flow written for a newer auto says so plainly instead of half-loading, and a KAT note saved in a flows folder isn't mistaken for a flow.
- **Fixed: agent handover checks the right process.** When a brief says a job is still running, a process with the same program name used to be enough, so a reused process id running a different script passed. Now the arguments must match too, and quoted arguments in a brief are understood.
- **Clearer: an agent out of usage says so.** When an agent CLI stops because its account reached a usage limit, the failure now says exactly that, with the agent's own words about when it resets, instead of an exit code and a page of JSON. Continue later with `auto resume`, or switch agents with `--brand` or `--fallback`.

## 0.2.5 (2026-12-03)

- **Steer a run while it works: `auto note`.** Add a note to a run in progress, and the agent gets it without stopping.
  - With Claude Code, a note arrives right after the agent's next tool call, or just before it finishes.
  - `--now` refuses the agent's next action with your note as the reason, so it changes course at once.
  - `--hard` stops the agent and continues the same conversation with your note, for an agent stuck in one long step. auto shows what that costs first.
  - Other agents get notes at the next natural pause: the next step, link, file or retry.
  - `auto note --list` shows where each note went. Flows that must not be steered set `"live_notes": false`. See [Live notes](docs/guides/live-notes.md).
- **A Run wizard in `auto ui`.** Running a flow is three steps you can move back and forth through:
  1. *What to work on*: This folder, choose files or folders, no files, or the flow's own files.
  2. *Settings*: each variable as its own field, a note, the agent, autonomy, cost cap and tags.
  3. *Review*: what will run, on what, and the equivalent command, then Dry run or Run.

  A step that's missing something says what and how to fix it. `ctrl+r` still runs straight away.
- **Choose where a new flow is saved.** After approving a draft in the Create tab, pick *This auto home*, *Your personal flows* (`~/.auto`), *This project*, another configured folder, or *Browse…* for any folder. You see which files go where before anything is written. If auto wouldn't find them from here, it offers to add the folder. On the command line: `auto create "…" --to DIR` and `auto new NAME --to DIR`.

## 0.2.4 (2026-12-03)

- **Running from `auto ui` just works.** The Run dialog checks that a run can start before leaving the UI. If something is missing, it says so in the dialog with the key that fixes it (*mark a target, or press . to use this folder*; a variable: ctrl+v), instead of leaving the UI to fail. You can pick **this folder** as the target. A **Run** button is reachable with Tab and Enter (ctrl+r still works). After a run, one key takes you back: *enter: back to auto ui · q: quit*.
- **Notes in the UI.** Add a note to any run (ctrl+n in the Run dialog) or to a resume. The note editor wraps, shows every line, takes several lines (alt+enter), and pasting multi-line text no longer submits it halfway.
- **Chain flows from the UI.** Press `c` on a flow to build a chain: add, remove and reorder links, give a link its own agent, model, check or variables, and see what each link hands to the next as you build. Save it (you see the file before it's written) or run it once. `c` on a saved chain edits it, and keeps whatever the builder doesn't show.
- **Fixed: `--var` values that only look like paths.** `--var base=origin/main` used to reach the prompt as `<your folder>/origin/main`, and `"path": false` was ignored. Now `"path": true` or `false` decides. Without either, a value is taken for a path only with evidence (`./a`, `~/a`, `out/report.md`, or a folder that exists), and auto says when it guessed.
- **A run where no agent started isn't offered a resume.** It says "no agent ran: fix the cause above, then run the flow again".
- **Smaller UI fixes:** the resume dialog is left-aligned and plainly worded, and wrapped lines in the details pane keep their indent.

## 0.2.3 (2026-12-03)

- **Continue a failed run instead of starting over.** `auto resume` now works on flow runs, not only chains. The files that worked are kept (not run or paid for again), and each failed one runs again, told why it failed. Add `--note "…"` to say what to do differently, `--recheck` to accept a fix you made by hand without running an agent, or `--continue` to send each failed file back into its own agent conversation. A failed run ends by printing the command, and `--json` reports carry `run_id` and `resume`. See [Resuming a failed run](docs/guides/resuming.md).
- **Interrupted runs resume straight away.** Runs record their units and their process, so after Ctrl+C `auto resume` knows which files were done, which were mid-way (and says so to the agent), and which never started. A run whose process is still alive is never resumed under it.
- **Agents know which commands they may run.** Under `edits`, the prompt lists the flow's `allow_commands`, so a Claude Code, Copilot or Gemini agent doesn't spend its calls on refusals.
- **Safer advice for refused commands.** The suggestion keeps the subcommand (`git -C * log *`, `gh run list *`) and never offers a bare `git *` or `gh *` that would also allow a push. It skips shell keywords such as `for` or `cd`, and points out entries that can change or delete things.
- **Honest read-only folders.** Claude Code blocks file edits in a read-only folder, but not the commands a flow allows. auto now warns when an allowed command could still change one, and `--dry-run` says *file edits blocked; allowed commands aren't checked*.
- **In the dashboard:** a failed run shows *Continue this run* with every resume option, and resumed runs link to where they came from. Kept units aren't counted twice. The re-run command now keeps `--dir`, `--read-dir`, `--note` and the arguments after `--`.
- **In `auto ui`:** when a run fails, the UI offers to continue it (Enter to resume, `n` for a note, `k` to recheck, `c` to continue the conversation), and `R` on the Flows tab brings the offer back. Flow files with errors are listed with the reason instead of disappearing. The details pane shows variables, checks, cost caps, folders and chain links. The Run dialog sets autonomy, a cost cap and tags, asks for a chain's required variables, and keeps your marked files after a dry run.
- **Fixed:** `--note` on `auto resume` now adds to a chain's note instead of replacing it, and `auto resume -j 1` can lower a run's parallelism.

## 0.2.2 (2026-12-03)

- **Read-only folders.** Give an agent a folder it may read but not change: `"dirs": [{"path": "../data", "read_only": true}]` in a flow or chain, or `--read-dir ../data` for one run. Claude Code and Codex enforce it. Gemini and Copilot can't keep a single folder read-only, so auto tells the agent and warns you. `--dry-run` shows which applies, and `auto resume` keeps it.
- **Contradictions caught before you pay.** A read-only folder that contains the work folder, a declared output or a target the flow must edit stops the run before any agent starts.
- **Old failed runs say why too.** Runs recorded before 0.2.0 now show a reason in the dashboard and the run list, worked out from their attempts, or "no reason recorded" when there is nothing to go on. A check stopped by `--timeout` now says "timed out after Ns", and an agent killed by a signal names it.
- **Safer checks.** A `{{placeholder}}` inside `$( … )` or backticks within double quotes is now quoted as one argument, so an unusual file name can never run as a command.
- **Private run history.** Run records hold prompts, variables and agent replies, so they are now readable by you only (`0600`, in a `0700` folder). The agent's temporary skills folder is new and private every time, so another user on a shared machine can't tamper with it.
- **`plan` is truly read-only.** In a `--autonomy plan` run, the flow's `allow_commands` are no longer given to the agent, because an allowed script could still change files. auto warns when it leaves them out.
- **Narrower Copilot permissions.** An allowed `git status*` now becomes Copilot's `shell(git status)` instead of `shell(git)`, so `git push` stays refused. The same applies to `gh`, `npm`, `cargo` and the other tools Copilot matches by subcommand.
- **A friendlier README,** with three complete examples: a first flow in two minutes, a test-suite migration across 60 files, and a bug-to-fix chain with an approval gate.

## 0.2.1 (2026-12-03)

- **`dirs`: give the agent the folders a job needs.** Log folders, shared data, anything outside the work folder: declare them once in a flow or chain (`"dirs": ["../logs"]`), or add them for one run with `--dir` (also `--add-dir` / `--include-directories`). Each agent gets its own flag, so the same flow works with Claude Code, Codex, Copilot and Gemini, in every link of a chain, and `auto resume` keeps them.
- **Credential folders are never shared.** `~/.ssh`, `~/.aws`, `~/.gnupg` and other credential stores (and folders that contain them) are refused, like the root and home folders already were. A folder you name explicitly stops the run instead of being skipped quietly.
- **Clearer refusals.** When a headless agent is refused a command joined with `&&`, `;` or `|`, auto explains that every part needs allowing and names the exact `allow_commands` entries to add. A refused file outside the work folder points you to `dirs`, with the folder to add.
- **A chain's `--dry-run` shows every link:** its folders and its agent command, not just the first link's.
- **Fixed:** a folder whose name contains a comma could be split in two when handed to Gemini.

## 0.2.0 (2026-12-03)

- **Every failed run says why.** A failed run's error used to say only how many units failed ("1 of 1 runs failed"). The reason was in the record, but three levels down. Now the summary carries it: `2 of 5 runs failed; notes.md: no target file was changed`. The dashboard's *Needs attention* list, the run search and anyone reading the run files see it straight away.
- **A `reason` on every failed unit,** in the JSON report (`--json`, `--report`, the GitHub Action) and in the run history. It's the same one-line reason the terminal prints.
- **Comparisons name each agent's failure** (`failed: codex: exit code 1: …; gemini: timed out`), not just the agents' names.
- **Interrupted runs get a reason too.** A run stopped by Ctrl+C, a closed terminal or a crash can't record anything itself, so its record now says that.

## 0.1.9 (2026-12-02)

- **Agents learn to compose.** The agent guide (`auto guide`) and the `auto-flows` skill show how flows, chains, checks and `auto resume --recheck` combine into setup steps, validators, schema checks, approval gates, blind grading and spot checks. Agents build these from what's there instead of scripting around auto. The guide also lists what isn't built in yet.
- **Safer checks.** A placeholder inside a quoted string in a check (`test -s "{{out}}/index.json"`) now works. Before, it broke the path, and a folder name containing `$( )` could run as a command.
- **Variable defaults can use placeholders.** `"out": {"default": "{{path}}.review.md"}` and defaults that refer to other variables now work. Before, the placeholder stayed literal.
- **No crash on a closed pipe.** `auto … | head` stops quietly instead of panicking.
- **Cleaner test suite.** Tests no longer read your own `~/.auto` or start the agent CLIs installed on your computer.

## 0.1.7 (2026-12-01)

- **Blocked commands are reported.** In `edits` mode an agent can't get approval for a shell command that isn't in `allow_commands`, because nobody is there to approve it in a headless run. auto now warns about every refused call, suggests the `allow_commands` entry that fixes it, and lists the calls under `denied` in the JSON report and the Markdown summary.
- **Clearer chain error.** A one-link chain is still refused, and the error now says how to gate a single flow: give it a `check`.

## 0.1.6 (2026-12-01)

- **Agent handover.** Hand work from one agent session to another, same brand or across Claude, Codex, Gemini and Copilot, with every step checked against the repository and the running processes. See [Agent handover](docs/guides/agent-handover.md).
- **Never lose the resume line.** Every agent run prints its conversation (`conversation: cd ~/proj && claude --resume <id>`), and the dashboard shows it with a copy button.
- **Handovers on the dashboard,** and exported commands pre-approve their tools in Claude Code.

## 0.1.5 (2026-12-01)

- **Run tags.** Label runs with `--tag weekly` (or `AUTO_TAGS=ci` in CI), then find and filter them on the dashboard.
- **A richer dashboard,** and fixes from a full code review.

## 0.1.4 (2026-12-01, since 0.1.1)

- **First launch asks first,** and agents only get the folders of the files they work on.
- **Retries learn from failures,** and results are honest (`must_edit`, failing checks shown).
- **Chains** with checked handovers and `auto resume`, and **cost limits** with `--max-cost`.
- **The dashboard in the background,** with accurate numbers per agent.

All releases: [releases page](https://github.com/leondavi/auto/releases).
