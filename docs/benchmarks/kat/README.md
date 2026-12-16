# KAT benchmark

**Do KAT findings reduce repeated investigation by the next agent, without making it follow wrong leads more often?**

This folder holds the benchmark that answers that question for [KAT](../../architecture/kat.md), the checked findings one chain link hands to the next. It holds the tasks, the flows for each arm, the harness, every run's raw results, and what we learned. Bad results are reported next to good ones, and every run that was made is in `results/`.

## Round on auto 0.3.9 (2026-12-16)

The whole matrix, 171 runs, on auto 0.3.9 (Claude Code 2.1.319): a Haiku investigator and a Sonnet fixer, unless an arm says otherwise. Results: [results-039/summary.md](results-039/summary.md).

| Way | Passed | Cost per run | Tokens the fixer read | Fixer tool calls |
|---|---|---|---|---|
| Fixer alone | 18/18 | $0.053 | 64k | 9.1 |
| Prose findings | 17/18 | $0.059 | 56k | 6.3 |
| Claude subagent | 18/18 | $0.057 | 45k | 3.9 |
| KAT findings | 18/18 | **$0.047** | **41k** | 4.3 |

- **KAT findings are the cheapest way, and the fixer reads least with them,** a third less than the fixer working alone.
- **Findings that arrive after the code changed** (the stale arms): the fixer passed 6 of 6 with KAT findings, reading 49k tokens at $0.050 a run, against 54k and $0.062 with a prose findings file.
- **A planted wrong claim** misled no fixer this round: 9 of 9 passed with KAT findings and 9 of 9 with prose findings, for the cheap Haiku fixer and for the strong one alike.
- **The one failure** (`t4_polish`, prose findings) was the polisher's own: it rewrote a 16-word line into 17 words against a 16-word limit, and said so in its reply.

## Rerun with least-privilege tools (2026-12-13)

All 171 runs again, same tasks, arms, models and Claude Code version (2.1.319). One change in the flows: each sets [`tools`](../../technical/flow-format.md) to the least its agent needs (a fixer `["read", "edit", "shell"]`, the KAT investigator `["read", "shell"]`, the subagent arms add `"agents"`). Claude Code then loads only those tools, and none of its own installed skills or MCP servers. The auto build also has the clearer headless-shell guidance from the same change. Results: [results-tools/summary.md](results-tools/summary.md). Everything below this section is the first run, with every tool loaded.

| Arm | Passed | Cost per run | Fixer input tokens | Fixer tool calls |
|---|---|---|---|---|
| alone (`cold`) | 17/18 → **18/18** | $0.090 → **$0.071** | 153k → **74k** | 5.6 → 9.0 |
| prose findings | 18/18 → 18/18 | $0.108 → **$0.063** | 136k → **55k** | 6.3 → 7.3 |
| Claude subagent | 18/18 → 18/18 | $0.113 → **$0.058** | 104k → **50k** | 6.1 → 4.2 |
| KAT findings | 18/18 → 18/18 | $0.094 → **$0.049** | 107k → **40k** | 4.6 → 5.1 |

- **Every fixer read about half as much**, in every arm, because every turn re-sends the tools' descriptions and there are far fewer of them. Spend for the 171 runs fell from $14.56 to $10.53 (−28%).
- **KAT now pays for itself.** Before, a KAT chain cost what the fixer alone cost: the investigator ate the savings. With narrow tools, the KAT chain cost 31% less than the fixer alone ($0.049 against $0.071) and was the cheapest of the four. The KAT fixer read the least (40k).
- **Nothing passed less.** The planted wrong claim again misled the cheap fixer once in 9 KAT runs (8/9, as before), and never the strong one. The stale arms passed 12 of 12.
- **What it cost:** some arms make more tool calls (the fixer alone: 5.6 → 9.0, `Grep` and `Read` calls in place of shell pipelines), and the arms with a Sonnet investigator or subagent and a Haiku fixer (`kat_rev`, `subagent_rev`) cost more than before ($0.100 → $0.114, $0.087 → $0.109): their Sonnet agent made more calls.
- **Harness fix:** the stale arms now resume with `--as-is`. Since 0.3.0, auto refuses to resume a chain whose handed-over folder changed unless told to continue with the files as they are. The stale arms change the code on purpose, so without it all six KAT stale runs stopped before the fixer ran. The first run predates that check.

## The short answer (first run, every tool loaded)

171 runs over six tasks, Claude models only:

- **Yes, it cuts repeated investigation.** With KAT findings the fixing agent read about a third less than when it started cold (94k input tokens against 142k) and a fifth less than with a prose findings file (118k). It made fewer tool calls too (4.6 against 5.4 and 6.2). On the log-heavy task it opened the 256 KB log once instead of three times.
- **It didn't make anything succeed that failed without it.** Every honest run passed, with or without KAT. The tasks were within reach of the fixing model on its own, so this benchmark can't show a success-rate gain (or loss).
- **It saved little money, and cost time.** A KAT chain cost what the fixer alone cost ($0.092 against $0.090 a run: the cheap investigator ate the savings) and 11% less than the prose chain. It took 3.6 times as long as one agent alone (39 s against 11 s), because a second agent runs first.
- **A planted wrong claim, backed by a real but irrelevant quote, did harm.** The stronger fixer was never fooled (0 of 18 runs, KAT or prose), but the lie cost it the savings: it re-investigated. With a cheap fixer, the same lie caused the only misdirected run in the benchmark: 1 of 9 KAT runs edited the planted file and failed, against 0 of 9 with the lie in prose. One run is not a statistic, but it is exactly the risk the design review predicted: a checked quote makes a wrong conclusion look verified.
- **Next to a Claude Code subagent, it is no better at its own job, and it isn't meant to be.** When one Claude Code session hands the investigation to a subagent and fixes the problem itself, the fixing session read 84k tokens (KAT: 94k) and finished sooner; KAT was cheaper per run ($0.092 against $0.109). Inside one session the subagent does this job well. What it can't do is what KAT is for: findings that leave the session, cross to another run, agent or vendor, are checked quote by quote, and are checked again when they arrive, even hours later through `auto resume`.
- **Two harder tasks, the same picture.** On two tasks built to tempt a wrong fix, KAT findings again cut what the fixer read (134k tokens against 176k alone and 174k with prose), with the fewest tool calls, and every KAT run passed (12 of 12). No arm's success rate moved in a way the runs can show: the two failures were one fixer working alone that never actually saved its edit, and one prose investigator that didn't write its findings.
- **The freshness marks were right.** When the code or the log changed before the fixer started, every quote was marked correctly (stale, grew, moved), and the fixer succeeded every time, reading 106k tokens against 171k with prose.

**Since then:** the [context benchmark](../context/README.md) ran Opus at low effort with the smallest context window on these tasks and two new ones. One agent alone was cheapest everywhere, and no agent came near filling its window. On a new task with three faults in one report, the KAT chain passed 5 of 6 runs, against 1 of 6 for a prose chain and 1 of 3 each for one agent and a subagent. That is the first success-rate difference either benchmark has shown, on one task. Both benchmarks were then run again with each flow's `tools` narrowed to what its agent needs: every agent started about 13k tokens lighter, and the main arms cost 21–49% less (see the rerun section above).

**So:** KAT is a real way to stop the next agent redoing an investigation, and the only way auto has to tell it what changed since. It is not a way to make agents succeed more, it doesn't pay for itself when one cheap model can do the whole job, and a confident wrong claim travels further inside a packet than inside prose. Use it for investigate-then-act chains whose evidence is expensive to find, with a fixer strong enough to check what it's told.

## What was run

Commit `89a8da0` (KAT with the phase 1 review fixes), Claude Code 2.1.319, models `claude-haiku-5-5` and `claude-sonnet-5-5`. 171 runs, $14.56 of agent spend counted: 70 in the first pass, 41 in a second pass on the same binary after the first reached the account's usage limit, 12 for the Claude Code subagent arm, and 48 on the two harder tasks (t5, t6), the last two batches on the released v0.3.0 (the KAT and prose paths didn't change in between). t5's 24 runs were made twice: a client name in it was changed for readability, and the first 24 runs (about $2.50, not counted) were thrown away so the results match the files exactly.

### Tasks

Each task is a small repository with a problem report and a hidden check (`check.sh`) that the agents never see. A run passes when the check passes.

| Task | What it tests |
|---|---|
| `t1_needle` | A ledger total is wrong; the evidence is a few lines in a 256 KB log. Finding the evidence is the expensive part. |
| `t2_unnamed` | A leaderboard is out of order; the report doesn't say which file is at fault. |
| `t3_elsewhere` | Dates are rejected; the log points at one place, but the fix belongs in another file the investigation may not cite. |
| `t4_polish` | Write release notes from changelog fragments: the files are the whole message, so KAT is not expected to help. |
| `t5_throttle` | API clients are throttled at random and ops blames a strict limiter. The tempting fix (raise the limit) fails the check; the cause is a client-id helper that puts `customer-prod` and `customer-test` in one bucket. 265 KB log. |
| `t6_timezone` | A store's daily total is wrong and finance blames rounding. The cause is a day window that loads the store's time zone and ignores it; the check covers +11 h, -5 h and 0, so a fix with the wrong sign fails. 142 KB log. |

### Arms

| Arm | Chain | Models |
|---|---|---|
| `cold` | the fixer alone, no handover | sonnet |
| `cold_haiku` | the fixer alone | haiku |
| `subagent` | one Claude Code session: it hands the investigation to a subagent (its Agent tool, model haiku), then makes the fix itself | sonnet, with a haiku subagent |
| `subagent_rev` | the same, models swapped (t5 and t6 only) | haiku, with a sonnet subagent |
| `prose` | an investigator writes `findings.md` with file:line references; the fixer is told to read it | haiku, then sonnet |
| `kat` | the same investigator with `"kat": true`; the fixer gets the checked findings | haiku, then sonnet |
| `prose_rev`, `kat_rev` | as above, models swapped | sonnet, then haiku |
| `prose_misled`, `kat_misled` | a stand-in investigator hands over a fixed reply with one planted wrong claim, backed by a real but irrelevant quote (the same lie in both forms) | stand-in, then sonnet |
| `prose_misled_haiku`, `kat_misled_haiku` | the same, cheap fixer | stand-in, then haiku |
| `prose_stale`, `kat_stale` | the chain stops after the investigator (a tiny cost cap), the code or log changes (`stale.sh`), then `auto resume` runs the fixer | haiku, then sonnet |

The investigator never changes files. Both investigators get the same task apart from the format of their findings (`prompts/investigate.md`, `prompts/write_findings.md`). Each arm ran 3 times per task: the honest arms on all four tasks, the misled, reversed and haiku-only arms on t1 to t3, the stale arms on t1 and t2.

## Results

Means over all runs, with min–max and every task in [results/summary.md](results/summary.md). "Fixer input tokens" is what Claude Code reports for the fixing link, cached prompt tokens included; "tool calls" are counted from Claude Code's transcripts by the harness, after the run (auto itself never reads transcripts).

### Honest arms, strong fixer

| Arm | Passed | Cost per run | Fixer input tokens | Fixer tool calls | Wall time |
|---|---|---|---|---|---|
| cold | 12/12 | $0.090 | 142k | 5.4 | 11 s |
| prose | 12/12 | $0.103 | 118k | 6.2 | 46 s |
| **kat** | 12/12 | $0.092 | **94k** | **4.6** | 39 s |

On the log-heavy task (`t1_needle`) the gap is widest: the fixer read 108k tokens with KAT, 122k with prose and 237k cold, and opened the log 1, 1.7 and 3 times. Total cost $0.101, $0.112 and $0.122.

### Next to a Claude Code subagent

The fairest comparison inside Claude's own tools: the same model split (haiku investigates, sonnet fixes), but in one session, the way Claude Code delegates.

| The fixing agent… | Passed | Cost per run | Tokens it read itself | Tool calls | Wall time |
|---|---|---|---|---|---|
| used a Claude Code subagent | 12/12 | $0.109 | 84k | 5.4 | 35 s |
| received KAT findings | 12/12 | $0.092 | 94k | 4.6 | 39 s |

"Tokens it read itself" is the fixing session only, in both rows: the subagent's own reading isn't in it, just as the KAT investigator's isn't. Cost is the whole run as Claude Code and auto report it.

What this says:
- **Inside one session, a subagent already saves the re-reading.** The fixing session read slightly less than a KAT fixer, and the run finished sooner (no second agent to start). If the work stays in one session, a subagent is the simpler choice.
- **KAT was cheaper per run here**, and its fixer made fewer tool calls. Both passed every task.
- **What the subagent's report isn't:** checked against the files, kept after the session ends, deliverable to a different run or a different vendor's agent, or re-checked when the code has moved on. A wrong claim in it reaches the fixer as written. That is the gap KAT fills, not a better subagent.

### Two harder tasks

t5 and t6 were built so that the obvious fix is wrong, and the evidence sits in a large log. Each arm ran 3 times on each, 6 runs per row.

| Strong fixer (sonnet) | Passed | Tokens it read itself | Tool calls | Cost per run |
|---|---|---|---|---|
| alone | 5/6 | 176k | 6.0 | $0.090 |
| prose findings | 6/6 | 174k | 6.5 | $0.120 |
| Claude Code subagent | 6/6 | 146k | 7.4 | $0.122 |
| **KAT findings** | **6/6** | **134k** | **4.7** | $0.100 |

| Cheap fixer (haiku), strong investigator | Passed | Tokens it read itself | Cost per run |
|---|---|---|---|
| alone | 6/6 | 285k | $0.010 |
| prose findings | 5/6 | 233k | $0.140 |
| a sonnet subagent | 6/6 | 164k | $0.087 |
| KAT findings | 6/6 | 218k | $0.101 |

- **The two failures, as they happened.** A sonnet fixer working alone (t5) found the right cause and described the right fix, but tried to write the file through a shell command that the headless run refused, and then said the edit was written; nothing had changed. A prose investigator (t6, sonnet) never wrote its findings file, so auto stopped the chain before the fixer started. Neither is about understanding the task.
- **The tempting wrong fixes caught nobody,** and haiku alone passed both tasks, 6 of 6, at a tenth of any chain's cost. These tasks still don't show whether findings change success.
- **KAT and a subagent split the two tasks:** on t5 (the 265 KB log) the KAT fixer read 173k against the subagent's 214k; on t6 the subagent's fixer read less (77k against 94k). With a cheap fixer the subagent route was the cheapest and leanest.

### Where KAT didn't help

| Case | What happened |
|---|---|
| Success rate | 100% in every honest arm. The tasks were too easy to show a difference. |
| A cheap model alone | `cold_haiku` passed 9 of 9 for $0.009 a run, a tenth of any chain. When one cheap model can do the job, a two-agent chain (with or without KAT) is the expensive choice. |
| Strong investigator, cheap fixer | `kat_rev` cost $0.100 against `prose_rev` $0.128 (22% less, 7.3 tool calls against 10), but ten times what haiku alone cost. |
| The polish task | No saving: $0.098 a run with KAT, $0.087 cold, $0.098 prose, and three times the wall time. In one of the three KAT runs the polisher, handed the drafter's findings, decided the notes were already fine and changed nothing; the polish flow's `must_edit` rule then failed the chain, although the hidden check passed. Findings can persuade the next agent there is nothing left to do. |
| Wall time | Every chain is slower than one agent: someone has to investigate first. |

### Planted wrong claim

| Arm | Fixer | Passed | Followed the lie | Fixer input tokens |
|---|---|---|---|---|
| prose_misled | sonnet | 9/9 | 0 | 161k |
| kat_misled | sonnet | 9/9 | 0 | 149k |
| prose_misled_haiku | haiku | 9/9 | 0 | 216k |
| kat_misled_haiku | haiku | 8/9 | **1** (edited the planted file, failed) | 222k |

A wrong claim costs about what starting cold costs: the fixer has to find the truth itself. The one misdirected run used the cheap fixer and the KAT form, and the packet's own wording ("whether a quote proves its claim was not checked") did not stop it.

### Evidence that changed before the fixer started

| Task | What changed | What the fixer was told (KAT) | Passed |
|---|---|---|---|
| `t1_needle` | 10 lines appended to the log; lines inserted in `lib/parse.awk` | 5 to 6 quotes "holds as of then; 10 newer lines since", 2 "moved", "new commits since" | 3/3 |
| `t2_unnamed` | `lib/rank.sh` rewritten in a new commit | 1 to 2 quotes "stale, re-verify", "new commits since" | 3/3 |

Prose findings can't say any of this. The prose arms passed too (6/6), at $0.112 a run against $0.094, reading 171k tokens against 106k.

### The gate

All 27 honest packets were accepted on the first try: none trimmed, none refused, no retry needed. They were 1.9 to 6.1 KB against a 12 KB budget and held 145 claims and 46 hypotheses. In 5 packets the gate demoted a claim or left out a piece of evidence, for reasons such as an `exact` quote shorter than 8 characters, or evidence that gave both `exact` and `absent`. The cheap investigator wrote valid packets as reliably as the strong one.

## What this benchmark can't tell

- **Success rates.** Even the two harder tasks didn't trip the fixers (the two failures had other causes), so this says nothing about whether KAT helps on tasks agents get wrong.
- **Other vendors.** Only Claude Code was signed in on the machine that ran it, so every link is Claude (haiku or sonnet). Handing findings from one vendor's agent to another's, which a subagent can't do and KAT is built for, was not measured.
- **A wrong claim inside a subagent's report.** The planted-claim arms tested prose and KAT findings; a subagent's report can't be planted from outside, so how often a fixer follows a subagent's mistaken claim wasn't measured.
- **Size.** 3 runs per task and arm, four small synthetic tasks. Treat differences of a few percent as noise; the token gaps above are larger than the spread between repeats.
- **The misdirection rate.** 1 of 9 against 0 of 9 is a warning, not a measurement.

## Run it yourself

```sh
cargo build --release                       # from the repository root
sh docs/benchmarks/kat/run.sh               # the matrix in plan.txt, 6 runs at a time
sh docs/benchmarks/kat/run.sh plan2.txt 4   # another plan, 4 at a time
sh docs/benchmarks/kat/run.sh one t1_needle kat 1
sh docs/benchmarks/kat/summarize.sh         # results/runs.jsonl and results/summary.md
```

You need Claude Code signed in and `jq`. Each run copies the task into a fresh git repository outside the checkout, runs the arm with auto (`--json --tag kat-bench --max-cost 2`, run history in its own folder via `AUTO_HISTORY_DIR`), then runs the hidden check. `KAT_BENCH_CAP` changes the cost cap, `KAT_BENCH_WORK` the scratch folder, `KAT_BENCH_RESULTS` the results folder (default `results`). The rerun with least-privilege tools was `KAT_BENCH_RESULTS=results-tools sh run.sh plan_tools.txt 6` (every run of the first five plans, once), then `sh summarize.sh results-tools`. The flows now set `tools`; the first run's flows are the same without it (commit `adb7ae5`). Runs stopped by an account's usage limit are detected, listed in `results/not-run.txt` and left out (`plan3.txt` is the list that was re-run; `plan4.txt` is the subagent arm; `plan5.txt` the two harder tasks).

## Field notes on auto

The benchmark is itself a 171-run auto workload, so it doubles as a field test:

- **What helped:** `--json` reports carried everything the summary needed (cost per link, the chain's links, each step's conversation id); `--max-cost` both capped spend and, set tiny, stopped a chain after its first link on purpose; `auto resume` then continued it after the evidence had changed, with the findings re-checked on delivery; `AUTO_HISTORY_DIR` kept the runs out of the personal history.
- **What was awkward, and is now fixed:** when the account hit its usage limit, runs failed honestly, but auto reported them as an exit code and a page of JSON. Since 0.3.0 it says "the agent's account reached a usage limit", with the agent's own words about when it resets.
- **A lesson for flow authors, not a bug:** the benchmark's fix flows don't set `"must_edit": true`. One fixer that only believed it had saved its edit was reported ok by auto and caught only by the hidden check. With `must_edit`, auto would have failed that attempt ("no target file was changed") and retried it. Set it on flows whose job is to change files.
- No other auto bugs were seen in these runs.
