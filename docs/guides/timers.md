# Timers: run a flow again and again

Some work repeats: triage the inbox every 15 minutes, check whether CI went green, summarise new log lines each hour. Without a timer, an agent has to wait and re-run the flow itself, which keeps it busy and re-reads its whole conversation on every check. A timer hands that loop to auto. You approve it once. Then auto runs the flow, checks the result, waits, and runs it again, and no agent waits in between.

```bash
auto triage --every 15m --times 8 --max-cost 2 --until 'test -f inbox/DONE'
```

A timer always has limits:

| Limit | Option | Default |
|---|---|---|
| how many runs | `--times N` | **1** (at most 100) |
| how long it lives | `--for DUR` | every run plus an hour (at most 24h) |
| what all its runs may spend together | `--max-cost USD` | **required** |
| failed runs in a row before it stops | `--max-failures N` | 2 |
| timers active at once | (fixed) | **5 in all, across every project**: they are counted in your run-history folder, which all your projects share (unless `AUTO_HISTORY_DIR` points elsewhere). Ended timers don't count. |

Durations are written like `90s`, `15m`, `1h30m`. Runs are at least a minute apart.

## Starting one

| Option | What it does |
|---|---|
| `--every DUR` | Run the flow again this long after each run ends. Runs never overlap. Needs `--times N` (more than one run) or `--if CMD`: with the default single run it would repeat nothing, so auto refuses it and says what to add. |
| `--delay DUR` | Wait this long before the first run (default: start now). `--delay 30m` alone means one run, half an hour from now. |
| `--until CMD` | End the timer early once this command passes (exit 0). It is checked before every tick (skipped ones too) and right after each run. |
| `--if CMD` | At each tick, run the flow only if this command passes. Otherwise no agent starts and the tick doesn't count as a run. This is the cheap way to poll: a shell check decides whether there is work at all. `--every 5m --if 'test -f inbox/new'` with the default single run waits for the file, then runs once. |
| `--yes` | Approve without a terminal: the user agreed to the preview. |

Every other option of a normal run works too: `--path`, `--var`, `--brand`, `--model`, `--each`, `--batch`, `--then`, `--check`, `--tag`, `--dir`. A timer can repeat a chain as well.

Before anything runs, auto shows what will happen unattended:
- how many runs, how often, for how long, and the worst-case cost;
- each agent's autonomy and tools;
- what each run gets: its targets, variables, model, extra check, note, and any arguments for the agent CLI (after `--`);
- warnings, for example that the agent doesn't report costs, that the runs may edit files in the folder you are working in, or that its lifetime (`--for`, at most 24h) is too short for all its runs at that interval.

`--dry-run` prints this preview and starts nothing. A person approves it in a terminal, or passes `--yes` after agreeing to it. Two kinds of timer always need a person at a terminal: a flow with `full` autonomy, and one given arguments for the agent CLI. Those arguments can widen what the agent may do in ways the flow doesn't show.

What each run gets is exactly what auto parsed and showed, wherever the options were typed (`auto run -p notes.md triage --every 15m …` included).

The commands in `--if` and `--until` run with `sh -c` (Windows: `cmd /C`) in the timer's folder, with up to 60 seconds each. They get `AUTO_TIMER` (the timer's id), `AUTO_TIMER_RUNS` (runs so far), `AUTO_FLOW`, `AUTO_HOME` and `AUTO_VAR_<NAME>` for each `--var`. Unlike a flow's `check`, they get no `{{placeholders}}`. A stop request and the lifetime are honoured while one runs. A command that can't run at all (exit 126 or 127: not executable, not found, a typo) ends the timer with `error` right away, instead of failing quietly at every tick; the last command and its result are in `last_probe`.

## What runs

Each run is an ordinary auto run of the flow (`auto <flow> … --json`), tagged `timer:<id>`. Its checks, retries, fallback agents and KAT findings all apply. It is recorded in the run history and shown on the dashboard, and a failed one can be resumed with `auto resume <run id>`. A bare `auto resume` and `auto note` without an id leave timer runs out, since the timer decides what runs next.

The cap covers the whole timer. Each run is started with a `--max-cost` of what is left, or the flow's own `max_cost` if that is lower (for a chain: its own cap, else the sum of its links' caps, or none if a link has no cap). As with any `--max-cost`, the cap is checked before each agent step: a step in progress can go over it, and so can several steps running at once under `--jobs`. Only agents that report a cost are counted (today, Claude Code), and the preview says when an agent's runs would go uncapped.

**The prompt cache.** auto normally asks Claude Code for a 5-minute prompt cache, since one run's calls come seconds apart. A timer whose runs are at least 4.5 minutes apart (by `--every`, or with `--if` once every gap between its runs so far has been that long) asks for the one-hour cache instead, so a tick reads the shared start of the conversation (Claude Code's own prompt, the tools, the flow's prompt and skills) at a tenth of the price instead of writing it again. It doesn't do this when you have chosen a lifetime yourself, through `CLAUDE_CODE_PROMPT_CACHE_TTL` or Claude Code's `promptCacheTtl` setting.

A timer ends when the first of these happens:

| End | Why |
|---|---|
| `done` | it made all its runs |
| `until` | `--until` passed |
| `failures` | `--max-failures` runs failed in a row, or its last run failed |
| `cost` | it spent its `--max-cost` |
| `expired` | its lifetime ran out. A run in progress gets 5 more minutes, then it is interrupted. |
| `stopped` / `flushed` | a person or the agent stopped it |
| `flow_changed` | the flow, one of its prompts or the auto config changed after it started |
| `restarted` | the computer restarted |
| `lost` | the timer process was killed or crashed |
| `error` | the timer couldn't run the flow at all (auto couldn't start, say) |

**The flow is locked.** When a timer starts, auto resolves the flow by name, along with the flows of a chain or `--then`, their prompts and their skills (every file of a skill folder). It records each file, and the auto config. Before each run it resolves them again. The timer ends instead of running something nobody approved if:
- a file changed, appeared or went missing;
- another file now wins a name (for example, a new flow in an earlier folder);
- the flow no longer resolves.

Start a new timer to run the new version.

**A timer never survives a restart.** It is a plain background process: nothing is registered with launchd, systemd, cron or Task Scheduler. After a restart it reads as `restarted`, and nothing starts it again. If the computer sleeps, the timer pauses. When it wakes, missed ticks become one run, never a burst.

## Watching, waiting, stopping

```bash
auto timer list [--all] [--active|--ended] [--json]   # this folder's timers (--all: every folder), with the flush log
auto timer status [FLOW|ID] [--all] [--json]           # how the timers of a flow are doing: runs done, passed, failed, timed out, left; time and money left
auto timer show <id> [--json]                          # the whole record: schedule, every run, spend, next run, how it ended
auto timer pause <id> / auto timer resume <id>         # hold runs (the lifetime keeps counting) / go on
auto timer wait <id> [--next | --after N] [--timeout SECS]   # until it ends, or a run you haven't seen ends
auto timer stop <id> [--now]                           # after its current run (or interrupting it)
auto timer flush [--all] [--now]                       # every active timer here (or everywhere)
```

An id can be shortened to any unique start or end of it.

`auto timer status <flow> --json` is what an agent asks while its timers work. It gives one summary per timer of that flow (this folder's, or every folder's with `--all`), active ones first:

| Field | What it says |
|---|---|
| `kind` | always `timer` (the same shape a timer started with `--json`, `stop`, `pause`, `resume` and `wait` print) |
| `status` | `waiting`, `running`, `paused` or `ended`; `not_responding: true` when its process is alive but silent (the computer may have slept) |
| `runs` | `times` (its count), `done`, `ok`, `failed` (of those, `timed_out` and `interrupted`), `skipped` (ticks `--if` skipped) and `left` |
| `time` | `left_s` of its lifetime, `expired`, `next_at` and `next_in_s` (no next run while paused) |
| `cost` | `spent`, `cap`, `left`, and `partial` when a run's agent ran without reporting its cost (a run where no agent ran costs nothing) |
| `end` | how it ended: `reason` (`done`, `until`, `flushed`, `stopped`, `expired`, …), `at` and `detail` |
| `stop` | who asked for a stop or a flush (`by`: `folder`, `terminal` or `ui`), when, and from which folder |
| `paused_since`, `pauses` | paused now and since when, and every pause with when it was resumed |
| `last_run` | the latest run: its `run_id`, `ok`, `reason`, `timed_out`, `interrupted`, cost, its agent's last reply (`output`, up to 1,000 characters) and `record`, the path to its full record |
| `last_probe` | the last `--if`/`--until` command: `passed`, `exit_code`, and the end of its output when it failed |
| `every_s`, `lifetime_s` | its schedule |

By default `status` lists every active timer and only the newest ended one of each flow; `--ended` lists every ended one too. `auto timer show <id> --json` prints the whole record, every run included.

**Waiting.** `auto timer wait <id>` blocks until the timer ends: exit 0 when it ended `done` or `until`, 1 otherwise, 2 when `--timeout` came first. `--next` returns as soon as a run finishes that you haven't seen: exit 0 when the new runs passed, 1 when any failed, 3 when the timer ended with no new run. Its JSON has the timer's summary, `new_runs` and `seen` (the summary leaves out `last_run` when `new_runs` has runs: the newest is there); pass `seen` back as `--after N` and no run is ever missed between two waits, however long you took in between:

```bash
seen=0
while auto timer wait "$id" --after "$seen" --json > last.json; do   # exit 3 (ended) or 1 (a run failed) ends the loop
  seen=$(jq .seen last.json)
  # react to the new runs in last.json
done
```

**Pause and resume.** `auto timer pause <id>` stops new runs (a run in progress finishes); `auto timer resume <id>` lets the timer go on, and a run that came due meanwhile starts at once. A pause doesn't stretch the lifetime: a timer paused past its lifetime ends `expired`, and a stop still ends a paused timer. Both follow the same permission rule as `stop`, with one exception: a timer a person paused (in a terminal or in `auto ui`) can only be resumed by a person, who confirms in a terminal or presses `p` in `auto ui`. Without a terminal, `auto timer resume` refuses and says what the user should run.

| Who | May |
|---|---|
| anyone, agents included | list, show, wait |
| anyone, from the timer's own folder (or a folder inside it) | stop, pause or resume it, without being asked: none of these goes past what was approved. Resuming a timer that a person paused is the exception |
| a person, in a terminal or in `auto ui` | stop, pause or resume it from anywhere else (a folder above it included), resume a timer a person paused, and flush |

Flushing has no `--yes`, and an agent started by auto can't ask for it. Without a terminal, `auto timer flush` refuses and says what the user should run in a terminal of their own.

A terminal is how auto asks for a person. It can't prove one answered: a program that fakes a terminal can answer too. So it is a guard against an agent acting on its own by mistake, not against one that works around it. Your agent CLI's own permission prompts, which ask before it runs `auto`, are the other half of that guard. Ended timers stay listed with why they ended, and a flushed one also records when, from where, and by whom. So an agent can always tell whether its timers were flushed. The newest 200 ended timers are kept.

`stop --now` interrupts the run in progress, and its agents are stopped. The run reads as interrupted, and `auto resume <run id>` can finish it. On Windows there is no gentler signal, so the run and its agents are stopped at once.

## For agents

A timer replaces a loop you would otherwise keep yourself, polling or re-running a flow:

1. Write or pick the flow. Give it narrow `tools`, a `check`, and an `--until` or `--if` condition when there is one.
2. Check that a slot is free (`slots` in `auto timer status --json` or in the `--dry-run --json` preview: 5 for all the user's projects, see below). Show the user `auto <flow> --every … --times … --max-cost … --dry-run` and get their go-ahead.
3. Start it with `--yes --json` and keep the `id`. It prints the timer's summary, the shape `status` gives.
4. While it works, `auto timer status <flow> --json` says how far it got: runs done, failed, timed out and left, time and money left, and whether it was paused, stopped or flushed. Run `auto timer wait <id>` (in Claude Code, as a background command), or `auto timer wait <id> --next` to react after each run. A tick that `--if` skips doesn't wake `--next`. Don't poll `auto timer show` in a loop: that is the cost the timer saves.
5. When you are done early, run `auto timer stop <id>` from the folder you started it in.

Nested timers are refused: an agent started by auto (`AUTO_DEPTH > 0`) or by a timer can't start one.

**At most 5 timers are active at once, counting every project, not just yours.** They are counted in the run-history folder, and all of a user's projects share it (it moves only with `AUTO_HISTORY_DIR`). So other projects' timers can use up the slots. Before starting one, check `slots` in `auto timer status --json` (`active`, `max_active`, `history_dir`); the preview shows it too, and `--dry-run --json` has it as `slots`. `auto timer list --json` has it as well, but it prints every timer's whole record (every run, the flow lock), which is many times longer. When all 5 are taken, the refusal lists each active timer with its folder. Free a slot by stopping one of your own (from its folder), or ask the user about the others; don't stop another project's timer to make room.

## When a timer pays

In the [timer benchmark](../benchmarks/timers/README.md) (a support inbox: six tickets over 12 minutes, checked every minute, Claude Haiku at low effort), every way of keeping the loop triaged all six tickets. What changed was the main agent's own work:

- With a timer, the main agent made 6–9 turns per run, against 17–31 when it kept the loop itself. With a fresh context it re-read about 95k tokens of its conversation in all, against 314–372k.
- With about 20k tokens of earlier context, as an agent has mid-session, a timer with `--if` was the cheapest per job: $0.0172, against $0.0183 for the agent's own loop, $0.0198 for a timer without `--if`, $0.0222 for its loop calling auto, and $0.0231 with subagents. Without `--if`, its idle runs made the timer cost a little more than the agent's own loop.
- With a fresh, small context, the agent's own loop was cheapest: $0.007 per job, against $0.0087 for a timer with `--if`. For short, frequent checks in a new session, a timer buys limits and records, not savings.
- Work handed to a timer goes on when the agent that started it stops.

Longer intervals (every 5 and 10 minutes, over 30 and 60 minutes): every arm triaged 6 of 6 and no agent quit early or skipped a check. With a fresh, small context the agent's own loop stayed the cheapest ($0.006 and $0.008 per job, against $0.0096 and $0.0122 for a timer with `--if`), while the timer made 10–14 main-agent turns against 15–20 (averages per arm) and re-read a third to a half less.

## In the dashboard and the UI

The dashboard's **Timers** tab (`6`) lists every timer with its state, runs, spend and next run, plus recent flushes. Click one for its page: what ends it (count, lifetime, cap, failures in a row, `--until` and `--if` with the last check), each run with why it failed, its pauses, and the commands that pause, resume or stop it. The dashboard only reads.

In `auto ui`, `t` on the Runs tab switches the list to timers. There, `p` pauses or resumes the selected one, `x` stops it (after its run, or now), and `F` flushes active timers (this folder's, or all). Stop and flush ask first.
