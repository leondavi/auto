# Timer benchmark

**When work repeats on a clock, who should keep the loop: the agent, its subagents, or an auto timer? What does each cost, how fast does it react, and does it finish the job?**

An agent asked to "watch the inbox and triage what comes in" has to wait and look again, over and over. It can do that in its own conversation (`sleep 60`, look, act, repeat), which re-sends that conversation on every check. It can hand each batch of work to a subagent or to `auto <flow>`. Or it can start an auto timer, which does the waiting and re-running outside any agent, and wait for it to end. This benchmark gives every approach the same live task and measures it.

## The task

`t1_inbox`: a support inbox. Over 11 minutes, a feeder (the harness, not an agent) drops six tickets into `inbox/` at fixed, irregular times: 20 s, 150 s, 170 s, 340 s, 490 s and 630 s after the start ([schedule.txt](tasks/t1_inbox/schedule.txt)). The agents never see a ticket before it arrives. Each ticket must be triaged into `triage/<name>` with a label (`kind/area`, by [LABELS.md](tasks/t1_inbox/repo/LABELS.md)) within about two minutes of arriving. At 720 s the inbox closes (`inbox/CLOSED`), and the job is done once every ticket is triaged.

The hidden check ([check.sh](tasks/t1_inbox/check.sh)) compares each label with a key the agents never see ([key.json](tasks/t1_inbox/key.json)), and measures each ticket's latency, from its arrival to its triage file. The labels are meant to be unambiguous: one wrong label is a mistake, not a judgement call.

`sh tools/pending.sh`, in the task folder, exits 0 when a ticket is waiting. Every arm may use it.

`t2_inbox_ctx`: the same inbox, but the main agent starts mid-session. It carries about 20k tokens of prior context: auto's own documentation at a pinned commit (whole files, up to 80 KB), framed as what it read earlier in the session ([make_context.sh](tasks/t2_inbox_ctx/make_context.sh), given as an appended system prompt). An agent that sets up repeated work is rarely fresh. An agent that keeps the loop re-sends that context on every check, so this task measures what the loop costs when the context isn't small.

A first try used all the docs, about 45k tokens. That put the main agent's context at about 76k from its first call, over Claude Code's compaction threshold, and an appended system prompt can't be compacted. Claude Code stopped every main agent after six turns ("Autocompact is thrashing"). In the timer arms, the timer had already started and finished the job alone (6/6). In the arms that keep the loop in the agent, the loop died with it (0–1 of 6). That shows work handed to a timer outlives the agent that started it, but it is an artefact of the setup, not a fair comparison. Those runs are kept apart in [results-t2-45k-thrash](results-t2-45k-thrash) and left out of the results below.

`t3_inbox_5m` and `t4_inbox_10m`: the same inbox over long horizons. The tickets arrive on t1's schedule stretched 2.5 and 5 times: over 30 and 60 minutes, the inbox closing at 30 and 60 minutes. The repeated work is spaced to match: the timers run `--every 5m` and `--every 10m`, and the agents keep their loops with `sleep 300` and `sleep 600` ([params](tasks/t3_inbox_5m/params)). Two things change at these intervals:
- **The prompt cache.** A check five minutes after the last one may find the cache gone. The main agents here run with Claude Code's own default cache lifetime, as an interactive session has, not the 5 minutes auto gives its own agents (`CACHE_DEFAULT=1`). Forcing 5 minutes would make the agent's own loop pay a full cache write on every check, which isn't how a person's session works.
- **Persistence.** Over an hour, an agent keeping the loop may stop early or skip a check. The harness counts the main agent's own looks at the inbox (`main_checks`), the longest stretch between them (`main_max_gap_s`), and whether it quit before the inbox closed.

## Arms

Every arm starts one **main agent** (a Claude Code session, `claude -p`) at the same moment as the feeder, with the same task text ([arms/common.txt](arms/common.txt)) and one paragraph saying how to do the repeated work:

| Arm | Who keeps the loop | Who triages | Main agent's tools |
|---|---|---|---|
| `timer` | an auto timer: `auto triage_new --every 1m --times 14 --for 15m --max-cost 2 --until '…CLOSED and nothing pending'`. The main agent starts it, then `auto timer wait`. | a fresh `triage_new` run per tick | read, shell |
| `timer_if` | the same timer with `--if 'sh tools/pending.sh'`: a tick starts no agent unless a ticket is waiting | a fresh `triage_new` run per tick with work | read, shell |
| `agent_loop_auto` | the main agent: `sleep 60`, `pending.sh`, repeat | `auto triage_new` when work waits | read, shell |
| `agent_loop` | the main agent | the main agent itself | read, edit, shell |
| `subagents` | the main agent | a subagent per batch of waiting tickets | read, edit, shell, agents |

`agent_loop_auto` is how an agent repeats work with auto today, without timers. The difference between it and `timer` is what moving the loop out of the agent changes. `agent_loop` and `subagents` are the ways without auto.

**Everything else is the same in every arm:** the model (Claude Haiku at `--effort low`, auto-compaction at 100k, [auto.config.json](auto.config.json)), the task text, the folder and the schedule. The worker flow [triage_new](flows/triage_new.json) has `tools: ["read", "edit"]`. The main agent's command is the one auto builds for the arm's `main_<arm>` flow (its tools and allowed commands), run directly with `claude -p`, because an agent started by auto may not start timers.

A run ends when the main agent has ended, the inbox has closed and no timer is active, or 18 minutes after the start (a main agent still going at 20 minutes is stopped). A timer still active at the end is stopped and counted as **stray**.

## What is measured

| Measure | How |
|---|---|
| correct | labels equal to the key (of 6) |
| missed | tickets with no triage file at the end |
| latency | per ticket, triage file time minus arrival time (mean and max per run) |
| cost | the main agent's `total_cost_usd` (subagents included) plus every auto run's reported cost |
| main turns, context | from the main agent's transcript ([measure.sh](../automation/measure.sh)): API calls, peak context, every call's context added up (what it re-read in total) |
| worker runs (idle) | auto runs started, and how many found nothing to triage |
| subagents | the main agent's Agent/Task calls |
| quit early | the main agent ended before the inbox closed |
| checks, longest gap | how many times the main agent itself looked at the inbox (`pending.sh`), and the longest stretch without a look (from the start); for the arms that keep the loop in the agent |
| stray | timers still active when the run ended |

## Running it

```bash
bash run.sh plan-pilot.txt 5                 # one run per arm of t1_inbox, five at a time (~18 min)
bash run.sh plan.txt 5                       # 3 runs per arm on t1 and t2 (30 runs, ~1.5 h)
bash run.sh plan-long.txt 15                 # 3 runs per arm on t3 and t4 (30 runs, ~2 h)
bash summarize.sh                            # the table below
```

Set `AUTO` to the auto binary to measure, `AUTO_BENCH_WORK` for the scratch folder, `AUTO_BENCH_RESULTS` for the results folder. Only Claude Code is used, so cross-vendor behaviour isn't measured.

## Results

60 runs: 3 per arm on each of the four tasks, on the timers development build of auto (its version still read 0.4.0: `results/auto-version.txt`) and Claude Code 2.1.353, on Claude Haiku at `--effort low`, five (t1, t2) or fifteen (t3, t4) at a time. A 5-run pilot is in [results-pilot](results-pilot), and the first, invalid try at t2 in [results-t2-45k-thrash](results-t2-45k-thrash). Per-run data: [results/runs](results/runs) (`meta.json`, the main agent's transcript, the worker runs and timer records). Regenerate the table with `bash summarize.sh`.

| task | arm | n | correct /6 | missed | latency s (mean / max) | cost $ (main + workers) | main turns | main ctx peak | main ctx total | worker runs (idle) | subagents | main quit early | stray timers | main checks (longest gap s) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| t1_inbox | agent_loop | 3 | 6 | 0 | 31 / 52 | 0.0071 (0.0071 + 0) | 23 | 17004 | 314077 | 0 (0) | 0 | 0 | 0 | – |
| t1_inbox | agent_loop_auto | 3 | 6 | 0 | 36 / 49 | 0.0117 (0.0075 + 0.0042) | 27 | 18317 | 371574 | 5 (0) | 0 | 0 | 0 | – |
| t1_inbox | subagents | 3 | 6 | 0 | 35 / 54 | 0.0145 (0.0145 + 0) | 19 | 23498 | 349890 | 0 (0) | 5 | 0 | 0 | – |
| t1_inbox | timer | 3 | 6 | 0 | 41 / 54 | 0.0116 (0.0037 + 0.0079) | 8 | 13840 | 97341 | 12 (7) | 0 | 0 | 0 | – |
| t1_inbox | timer_if | 3 | 6 | 0 | 38 / 61 | 0.0087 (0.0038 + 0.0049) | 8 | 13297 | 95609 | 5 (0) | 0 | 0 | 0 | – |
| t2_inbox_ctx | agent_loop | 3 | 6 | 0 | 36 / 57 | 0.0183 (0.0183 + 0) | 27 | 45666 | 1127408 | 0 (0) | 0 | 0 | 0 | – |
| t2_inbox_ctx | agent_loop_auto | 3 | 6 | 0 | 39 / 52 | 0.0222 (0.0178 + 0.0043) | 25 | 47281 | 1042598 | 5 (0) | 0 | 0 | 0 | – |
| t2_inbox_ctx | subagents | 3 | 6 | 0 | 32 / 51 | 0.0231 (0.0231 + 0) | 21 | 50736 | 960404 | 0 (0) | 5 | 0 | 0 | – |
| t2_inbox_ctx | timer | 3 | 6 | 0 | 38 / 51 | 0.0198 (0.012 + 0.0077) | 7 | 42151 | 292508 | 12 (7) | 0 | 0 | 0 | – |
| t2_inbox_ctx | timer_if | 3 | 6 | 0 | 38 / 61 | 0.0172 (0.0124 + 0.0048) | 8 | 42003 | 317402 | 5 (0) | 0 | 0 | 0 | – |
| t3_inbox_5m | agent_loop | 3 | 6 | 0 | 206 / 296 | 0.0061 (0.0061 + 0) | 17 | 16319 | 232741 | 0 (0) | 0 | 0 | 0 | 11 (304) |
| t3_inbox_5m | agent_loop_auto | 3 | 6 | 0 | 175 / 269 | 0.0107 (0.0063 + 0.0044) | 19 | 16642 | 248566 | 5 (0) | 0 | 0 | 0 | 11 (308) |
| t3_inbox_5m | subagents | 3 | 6 | 0 | 206 / 301 | 0.0134 (0.0134 + 0) | 15 | 23653 | 263012 | 0 (0) | 5 | 0 | 0 | 9 (304) |
| t3_inbox_5m | timer | 3 | 6 | 0 | 221 / 305 | 0.0102 (0.0037 + 0.0065) | 10 | 13335 | 117243 | 7 (2) | 0 | 0 | 0 | 4 (1837) |
| t3_inbox_5m | timer_if | 3 | 6 | 0 | 218 / 300 | 0.0096 (0.004 + 0.0057) | 11 | 13686 | 124153 | 5 (0) | 0 | 0 | 0 | 3 (1832) |
| t4_inbox_10m | agent_loop | 3 | 6 | 0 | 417 / 572 | 0.0084 (0.0084 + 0) | 20 | 17197 | 279963 | 0 (0) | 0 | 0 | 0 | 12 (604) |
| t4_inbox_10m | agent_loop_auto | 3 | 6 | 0 | 427 / 588 | 0.0136 (0.0078 + 0.0057) | 19 | 18062 | 256057 | 5 (0) | 0 | 0 | 0 | 13 (608) |
| t4_inbox_10m | subagents | 3 | 6 | 0 | 380 / 590 | 0.0163 (0.0163 + 0) | 16 | 23713 | 289783 | 0 (0) | 5.33 | 0 | 0 | 8 (604) |
| t4_inbox_10m | timer | 3 | 6 | 0 | 423 / 581 | 0.0136 (0.006 + 0.0076) | 14 | 15691 | 175690 | 7 (2) | 0 | 0 | 0 | 4 (3638) |
| t4_inbox_10m | timer_if | 3 | 6 | 0 | 418 / 575 | 0.0122 (0.0058 + 0.0063) | 14 | 14988 | 178962 | 5 (0) | 0 | 0 | 0 | 4 (3631) |

Costs are what the agents reported. "main ctx total" is every call's context added up: what the main agent re-read over the whole job. "main checks (longest gap s)" counts the main agent's own looks at the inbox and the longest stretch without one. In the timer arms those are the final check after the timer ended, so the long gap is expected there.

### What it shows

- **Every way finished the job.** All 60 runs triaged 6 of 6 tickets correctly, missed none and left no timer running.
- **A timer takes the loop out of the main agent.** The main agent made 7–14 turns with a timer, against 15–31 when it kept the loop itself. It re-read about 95k tokens instead of 314–372k on the 12-minute tasks, and 120–180k instead of 230–290k over 30 and 60 minutes.
- **Which way is cheapest depends on the main agent's context.** With a fresh, small context (about 16k tokens), the agent's own loop was the cheapest at every interval: $0.007, $0.006 and $0.008 per job at 1, 5 and 10 minutes, against $0.0087, $0.0096 and $0.0122 for a timer with `--if`. Re-reading a small, warmly cached context is cheap. With about 20k tokens of earlier context (t2), the timers were the cheapest ($0.017 with `--if`, against $0.0183–0.0231 for the others), because every look the agent takes re-sends that context.
- **`--if` is the way to run a timer.** It removed every idle run: 7 of 12 at 1 minute, 2 of 7 at 5 and 10 minutes. It was the cheapest auto arm on every task.
- **Persistence.** Over 30 and 60 minutes, with an explicit instruction to keep looping, every agent kept checking on schedule. The longest gaps were 304 s and 604 s, none quit early and none skipped a check. So in these runs a timer's persistence made no difference to the result. It did on the first try at t2, where Claude Code stopped every main agent after six turns: the timers finished the job on their own (6 of 6), and every loop kept by an agent died with it (0–1 of 6).
- **Reaction time** was the same within a few seconds per task. The interval sets it, not who keeps the loop.

### Limits of these numbers

- **The setup.** One task, one model (Haiku at low effort), Claude Code only, and 3 runs per arm.
- **Shared prompt cache.** Runs ran in parallel and shared a warm prompt cache, which helps every arm's repeated prefix.
- **The one-hour cache isn't measured.** The timer arms ran on a build before timers asked Claude Code for its one-hour cache when runs are at least 4.5 minutes apart. A timer running alone at 5 or 10 minutes would otherwise write its whole prefix again on every tick, so its worker cost there may now be lower.
- **Cache lifetimes differed by task.** In t3 and t4 the main agents used Claude Code's own default cache lifetime, as an interactive session does; in t1 and t2 they used 5 minutes.
- **No real session behind the agent.** The main agents had nothing else to do. An agent in the middle of a long, busy session that also has to remember a loop is the case these runs don't cover.
