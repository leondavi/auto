# KAT benchmark

**Do KAT findings reduce repeated investigation by the next agent, without making it follow wrong leads more often?**

This folder holds the benchmark that answers that question for [KAT](../../architecture/kat.md), the checked findings one chain link hands to the next. It holds the tasks, the flows for each arm, the harness, every run's raw results, and what we learned. Bad results are reported next to good ones, and every run that was made is in `results/`.

## The short answer

123 runs, Claude models only:

- **Yes, it cuts repeated investigation.** With KAT findings the fixing agent read about a third less than when it started cold (94k input tokens against 142k) and a fifth less than with a prose findings file (118k). It made fewer tool calls too (4.6 against 5.4 and 6.2). On the log-heavy task it opened the 256 KB log once instead of three times.
- **It didn't make anything succeed that failed without it.** Every honest run passed, with or without KAT. The tasks were within reach of the fixing model on its own, so this benchmark can't show a success-rate gain (or loss).
- **It saved little money, and cost time.** A KAT chain cost what the fixer alone cost ($0.092 against $0.090 a run: the cheap investigator ate the savings) and 11% less than the prose chain. It took 3.6 times as long as one agent alone (39 s against 11 s), because a second agent runs first.
- **A planted wrong claim, backed by a real but irrelevant quote, did harm.** The stronger fixer was never fooled (0 of 18 runs, KAT or prose), but the lie cost it the savings: it re-investigated. With a cheap fixer, the same lie caused the only misdirected run in the benchmark: 1 of 9 KAT runs edited the planted file and failed, against 0 of 9 with the lie in prose. One run is not a statistic, but it is exactly the risk the design review predicted: a checked quote makes a wrong conclusion look verified.
- **Next to a Claude Code subagent, it is no better at its own job, and it isn't meant to be.** When one Claude Code session hands the investigation to a subagent and fixes the problem itself, the fixing session read 84k tokens (KAT: 94k) and finished sooner; KAT was cheaper per run ($0.092 against $0.109). Inside one session the subagent does this job well. What it can't do is what KAT is for: findings that leave the session, cross to another run, agent or vendor, are checked quote by quote, and are checked again when they arrive, even hours later through `auto resume`.
- **The freshness marks were right.** When the code or the log changed before the fixer started, every quote was marked correctly (stale, grew, moved), and the fixer succeeded every time, reading 106k tokens against 171k with prose.

**So:** KAT is a real way to stop the next agent redoing an investigation, and the only way auto has to tell it what changed since. It is not a way to make agents succeed more, it doesn't pay for itself when one cheap model can do the whole job, and a confident wrong claim travels further inside a packet than inside prose. Use it for investigate-then-act chains whose evidence is expensive to find, with a fixer strong enough to check what it's told.

## What was run

Commit `89a8da0` (KAT with the phase 1 review fixes), Claude Code 2.1.319, models `claude-haiku-5-5` and `claude-sonnet-5-5`. 123 runs, $9.95 of agent spend in total: 70 in the first pass, 41 in a second pass on the same binary after the first reached the account's usage limit, and 12 for the Claude Code subagent arm, run later on the released v0.3.0 (the KAT and prose paths these arms use didn't change in between).

### Tasks

Each task is a small repository with a problem report and a hidden check (`check.sh`) that the agents never see. A run passes when the check passes.

| Task | What it tests |
|---|---|
| `t1_needle` | A ledger total is wrong; the evidence is a few lines in a 256 KB log. Finding the evidence is the expensive part. |
| `t2_unnamed` | A leaderboard is out of order; the report doesn't say which file is at fault. |
| `t3_elsewhere` | Dates are rejected; the log points at one place, but the fix belongs in another file the investigation may not cite. |
| `t4_polish` | Write release notes from changelog fragments: the files are the whole message, so KAT is not expected to help. |

### Arms

| Arm | Chain | Models |
|---|---|---|
| `cold` | the fixer alone, no handover | sonnet |
| `cold_haiku` | the fixer alone | haiku |
| `subagent` | one Claude Code session: it hands the investigation to a subagent (its Agent tool, model haiku), then makes the fix itself | sonnet, with a haiku subagent |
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

- **Success rates.** The honest arms never failed, so this says nothing about whether KAT helps on tasks agents get wrong.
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

You need Claude Code signed in and `jq`. Each run copies the task into a fresh git repository outside the checkout, runs the arm with auto (`--json --tag kat-bench --max-cost 2`, run history in its own folder via `AUTO_HISTORY_DIR`), then runs the hidden check. `KAT_BENCH_CAP` changes the cost cap, `KAT_BENCH_WORK` the scratch folder. Runs stopped by an account's usage limit are detected, listed in `results/not-run.txt` and left out (`plan3.txt` is the list that was re-run; `plan4.txt` is the subagent arm).

## Field notes on auto

The benchmark is itself a 123-run auto workload, so it doubles as a field test:

- **What helped:** `--json` reports carried everything the summary needed (cost per link, the chain's links, each step's conversation id); `--max-cost` both capped spend and, set tiny, stopped a chain after its first link on purpose; `auto resume` then continued it after the evidence had changed, with the findings re-checked on delivery; `AUTO_HISTORY_DIR` kept the runs out of the personal history.
- **What was awkward, and is now fixed:** when the account hit its usage limit, runs failed honestly, but auto reported them as an exit code and a page of JSON. Since 0.3.0 it says "the agent's account reached a usage limit", with the agent's own words about when it resets.
- No other auto bugs were seen in these runs.
