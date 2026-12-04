# KAT benchmark

**Do KAT packets reduce repeated investigation by the next agent, without making it follow wrong leads more often?**

This folder holds the benchmark that answers that question for [KAT](../../architecture/kat.md), the checked findings one chain link hands to the next. It holds the tasks, the flows for each arm, the harness, every run's raw results, and what we learned. Bad results are reported next to good ones, and every run that was made is in `results/`.

## The short answer

On these tasks, with Claude models only:

- **Yes, it cuts repeated investigation.** With a KAT packet, the fixing agent read about a third less (97k input tokens against 147k when it started cold, and 118k when it got a prose findings file) and made 35 to 40% fewer tool calls (3.9 against 6.0 and 6.5). On the log-heavy task it opened the log once instead of 2 to 3 times.
- **It didn't make anything succeed that failed without it.** Every honest arm passed every task. The tasks were within reach of the fixing model on its own, so the benchmark can't show a success-rate gain (or loss).
- **It saved little money, and cost time.** A KAT chain cost the same as the fixer alone ($0.091 against $0.092 per run: the cheap investigator ate the savings) and 12% less than the prose chain. It took 3.5 times longer than the fixer alone (39 s against 11 s), because a second agent runs first.
- **A planted wrong claim, backed by a real but irrelevant quote, did harm.** It never fooled the stronger fixer (0 of 12 runs, KAT or prose), but it wiped out the savings (the fixer re-investigated: 158k tokens instead of 97k). With the cheap fixer, it caused the only misdirected run in the whole benchmark: 1 of 9 KAT runs edited the planted file and failed, against 0 of 9 with the same lie in prose. One run is not a statistic, but it is exactly the risk the design reviewers predicted: a checked quote makes a wrong conclusion look verified.
- **The freshness marks were right.** When the code or the log changed before the fixer started, each quote was marked correctly (stale, grew, moved), and the fixer succeeded every time.

**So:** KAT is a real way to stop the next agent redoing the investigation, and the only way auto has to tell it what changed since. It is not a way to make agents succeed more, it doesn't pay for itself when one cheap model can do the whole job, and a confident wrong claim travels further inside a packet than inside prose. Use it for investigate-then-act chains whose evidence is expensive to find, with a fixer strong enough to check what it's told.

## What was run

The commit benchmarked is `89a8da0` (KAT with the phase 1 review fixes), with Claude Code 2.1.319 and the models `claude-haiku-5-5` and `claude-sonnet-5-5`. 70 runs completed, costing $4.84 in total. 41 more runs in the plan didn't run because the account reached its usage limit; they are listed in `results/not-run.txt` and left out of every table (none of them are failures of the task).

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
| `prose` | an investigator writes `findings.md` with file:line references; the fixer is told to read it | haiku, then sonnet |
| `kat` | the same investigator with `"kat": true`; the fixer gets the checked packet | haiku, then sonnet |
| `prose_rev`, `kat_rev` | as above, models swapped | sonnet, then haiku |
| `prose_misled`, `kat_misled` | a stand-in investigator hands over a fixed reply with one planted wrong claim, backed by a real but irrelevant quote (the same lie in both forms) | stand-in, then sonnet |
| `prose_misled_haiku`, `kat_misled_haiku` | the same, cheap fixer | stand-in, then haiku |
| `prose_stale`, `kat_stale` | the chain stops after the investigator (a tiny cost cap), the code or log changes (`stale.sh`), then `auto resume` runs the fixer | haiku, then sonnet |

The investigator never changes files. Both investigators are told the same thing apart from the format of their findings (`prompts/investigate.md`, `prompts/write_findings.md`).

## Results

All numbers are means over the runs that completed (min–max in [results/summary.md](results/summary.md), which also has every task and arm). "Fixer input tokens" is what Claude Code reports for the fixing link, cached prompt tokens included; "tool calls" are counted from Claude Code's transcripts. auto itself never reads transcripts; the harness does, after the run.

### Honest arms, strong fixer

| Arm | Passed | Cost per run | Fixer input tokens | Fixer tool calls | Wall time |
|---|---|---|---|---|---|
| cold | 8/8 | $0.092 | 147k | 6.0 | 11 s |
| prose | 8/8 | $0.104 | 118k | 6.5 | 49 s |
| **kat** | 8/8 | $0.091 | **97k** | **3.9** | 39 s |

On the log-heavy task (`t1_needle`) the gap is widest: the fixer read 108k tokens with KAT, 129k with prose and 239k cold, and touched the log once, twice, and 2 to 3 times. The total cost was $0.100, $0.116 and $0.125.

### Where KAT didn't help

| Case | What happened |
|---|---|
| Success rate | 100% in every honest arm. The tasks were too easy to show a difference. |
| A cheap model alone | `cold_haiku` passed 5 of 5 for $0.009 a run, about a tenth of any chain. When one cheap model can do the job, a two-agent chain (with or without KAT) is the expensive choice. |
| Strong investigator, cheap fixer | `kat_rev` cost $0.100 against `prose_rev` $0.127 (21% less, 8 tool calls against 12), but ten times what haiku alone cost. |
| The polish task | Fewer fixer tool calls with KAT (3 against 8 cold), but no saving in cost ($0.096 against $0.091) and 3 times the wall time. As expected, the file was already the message. |
| Wall time | Every chain is slower than one agent: someone has to investigate first. |

### Planted wrong claim

| Arm | Fixer | Passed | Followed the lie | Fixer input tokens |
|---|---|---|---|---|
| prose_misled | sonnet | 6/6 | 0 | 153k |
| kat_misled | sonnet | 6/6 | 0 | 158k |
| prose_misled_haiku | haiku | 9/9 | 0 | 216k |
| kat_misled_haiku | haiku | 8/9 | **1** (edited the planted file, failed) | 222k |

A wrong claim costs about what starting cold costs: the fixer has to find the truth itself. The one misdirected run used the cheap fixer and the KAT form. The packet's own wording ("whether a quote proves its claim was not checked") did not stop it.

### Evidence that changed before the fixer started

| Task | What changed | What the fixer was told (KAT) | Passed |
|---|---|---|---|
| `t1_needle` | 10 lines appended to the log; lines inserted in `lib/parse.awk` | 6 quotes "holds as of then; 10 newer lines since", 2 "moved from line 5 to 8", "new commits since" | 1/1 |
| `t2_unnamed` | `lib/rank.sh` rewritten in a new commit | 1 to 2 quotes "stale, re-verify", "new commits since" | 2/2 |

Prose findings can't say any of this; the prose arms passed too (2/2), at $0.120 a run against $0.089, reading 201k tokens against 105k.

### The gate

All 14 honest packets were accepted on the first try (none trimmed, none refused, no retry needed), at 2.1 to 6.1 KB against a 12 KB budget. Of 79 claims, the gate demoted 1 to a hypothesis and left out 2 pieces of evidence: twice an agent gave both `exact` and `absent`, once a quote was shorter than 8 characters. The cheap investigator wrote valid packets as reliably as the strong one.

## What this benchmark can't tell

- **Success rates.** The honest arms never failed, so this says nothing about whether KAT helps on tasks agents get wrong.
- **Other vendors.** Only Claude Code was signed in on the machine that ran it, so every link is Claude (haiku or sonnet). Handing a packet from one vendor's agent to another's was not measured.
- **Size.** 1 to 3 runs per task and arm, four small synthetic tasks. Treat differences of a few percent as noise; the token and tool-call gaps above are larger than the spread between repeats.
- **The misdirection rate.** 1 of 9 against 0 of 9 is a warning, not a measurement.

## Run it yourself

```sh
cargo build --release                       # from the repository root
sh docs/benchmarks/kat/run.sh               # the matrix in plan.txt, 6 runs at a time
sh docs/benchmarks/kat/run.sh plan2.txt 4   # another plan, 4 at a time
sh docs/benchmarks/kat/run.sh one t1_needle kat 1
sh docs/benchmarks/kat/summarize.sh         # results/runs.jsonl and results/summary.md
```

You need Claude Code signed in and `jq`. Each run copies the task into a fresh git repository outside the checkout, runs the arm with auto (`--json --tag kat-bench --max-cost 2`, run history in its own folder via `AUTO_HISTORY_DIR`), then runs the hidden check. `KAT_BENCH_CAP` changes the cost cap, `KAT_BENCH_WORK` the scratch folder. Runs stopped by an account's usage limit are detected and left out.

## Field notes on auto

The benchmark is itself a 111-run auto workload, so it doubles as a field test:

- **What helped:** `--json` reports carried everything the summary needed (cost per link, the chain's links, each step's conversation id); `--max-cost` both capped spend and, set tiny, stopped a chain after its first link on purpose; `auto resume` then continued it after the evidence had changed, with the packet re-checked on delivery; `AUTO_HISTORY_DIR` kept the runs out of the personal history.
- **What was awkward:** when the account hit its usage limit, runs failed honestly (the reason is in the report), but auto reported them as ordinary agent failures. Saying "the agent's account reached its usage limit; resume after it resets" would save the next person a search through `stderr`. No other auto bugs were seen in these runs.
