# KAT benchmark

**Do KAT findings stop the next agent redoing an investigation, without making it follow wrong leads more often?**

This folder holds the benchmark that answers that question for [KAT](../../architecture/kat.md), the checked findings one chain link hands to the next: the tasks, the flows for each arm, the harness, and every run's results. Bad results are reported next to good ones.

## Results

291 runs on auto 0.4.0 and Claude Code 2.1.319, $11 of agent spend. A Haiku investigator and a Sonnet fixer, unless an arm says otherwise. Every table, task and run: [results-040/summary.md](results-040/summary.md).

The four headline ways ran **48 times each** (6 tasks × 8 repeats):

| Way | Passed | Cost per run | Tokens the fixer read | Fixer tool calls |
|---|---|---|---|---|
| Fixer alone | 48/48 | $0.037 | 60k | 7.5 |
| Prose findings | 48/48 | $0.040 | 50k | 6.7 |
| Claude Code subagent | 48/48 | $0.043 | 52k | 4.3 |
| KAT findings | 47/48 | **$0.033** | **39k** | **4.1** |

- **KAT findings are the cheapest way, and the fixer reads least with them:** 35% less than working alone, and less than with a prose findings file or a subagent's report. It also made the fewest tool calls.
- **The one KAT failure was a writing slip,** not a wrong lead: on the release-notes task, one bullet came out at 17 words, one over the hidden check's limit.
- **Every way passed nearly every run,** so these tasks show what KAT saves, not whether it makes a fixer succeed more.

### The other arms

Each ran 3 times per task, on the tasks it applies to: 18 runs or fewer each.

| Arm | What it tests | Runs | Passed | Cost per run | Fixer input tokens |
|---|---|---|---|---|---|
| `cold_haiku` | A cheap fixer alone | 15 | 15/15 | $0.004 | 98k |
| `kat_rev` | Sonnet investigates, Haiku fixes, KAT findings | 15 | 15/15 | $0.051 | 71k |
| `prose_rev` | The same with prose findings | 15 | 15/15 | $0.079 | 90k |
| `subagent_rev` | The same as a subagent | 6 | 6/6 | $0.061 | 79k |
| `kat_misled` | A planted wrong claim, KAT form, Sonnet fixer | 9 | 9/9 | $0.041 | 66k |
| `prose_misled` | The same in prose | 9 | 9/9 | $0.040 | 63k |
| `kat_misled_haiku` | A planted wrong claim, KAT form, Haiku fixer | 9 | **7/9** | $0.004 | 95k |
| `prose_misled_haiku` | The same in prose | 9 | 9/9 | $0.004 | 89k |
| `kat_stale` | The code changes before the fixer starts, KAT | 6 | 6/6 | $0.035 | 40k |
| `prose_stale` | The same in prose | 6 | 6/6 | $0.042 | 49k |

- **A strong investigator with a cheap fixer:** KAT findings cost 35% less than prose ($0.051 against $0.079), and the fixer read less.
- **A planted wrong claim never fooled the strong fixer,** in either form. **The cheap fixer was fooled twice in 9 runs with the KAT form,** and never with prose: both times on `t1_needle`, it edited the planted file and failed. A checked quote makes a wrong conclusion look verified, and a weak fixer may not check it. That is why KAT wants a fixer strong enough to check what it's told.
- **The stale arms didn't test staleness this round.** Each is meant to stop after the investigator, change the code, then resume. Here the investigator's tiny cost cap stopped it before it finished, so the resumed chain investigated after the change, and every quote reached the fixer marked fresh. Both arms passed every run, but they show nothing about freshness marks. The harness has since been fixed (see the arms below); these arms need a new run.
- **A cheap model alone is the cheapest of all:** `cold_haiku` passed 15 of 15 for $0.004 a run. When one cheap model can do the job, any two-agent chain is the expensive choice.

### The gate

All 69 honest packets (`kat`, `kat_rev`, `kat_stale`) were accepted: none trimmed, none refused. They were 2.0 to 5.6 KB against a 12 KB budget and held 302 claims and 111 hypotheses. In 9 packets the gate demoted a claim or left out a piece of evidence, mostly a quote that wasn't in the file it named. 2 of 48 KAT investigators needed a retry.

## How the runs were scheduled

The run repeated last round's run list: every line of the first five plans once ([plan_tools.txt](plan_tools.txt), 171 runs, 3 repeats per task and arm). Then the four headline ways ran repeats 4–8 of every task, which is why they have 48 runs each. That second plan isn't in the repository; every run it made is in the results folder.

## Design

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
| `prose_stale`, `kat_stale` | the chain holds after the investigator: its link `check` waits for a file outside the repository ([arm_kat_stale](flows/arm_kat_stale.json), [arm_prose_stale](flows/arm_prose_stale.json)). The investigator finishes with the run's full cap, and its findings are checked (KAT) or written (`findings.md`) before the code or log changes (`stale.sh`). The harness then creates the file and runs `auto resume --recheck --as-is`: the investigator isn't run again, and the fixer gets the findings as they were made. (Until the 0.5.3 harness, the hold was a $0.001 cost cap, which stopped the investigator before it finished; those results test nothing about staleness.) | haiku, then sonnet |

The investigator never changes files. Both investigators get the same task apart from the format of their findings (`prompts/investigate.md`, `prompts/write_findings.md`). Each flow sets [`tools`](../../technical/flow-format.md) to the least its agent needs: a fixer `["read", "edit", "shell"]`, the KAT investigator `["read", "shell"]`, the subagent arms add `"agents"`.

How many runs: `cold`, `prose`, `subagent` and `kat` 8 per task on all six tasks (48 each). Every other arm 3 per task: `cold_haiku`, `prose_rev` and `kat_rev` on t1, t2, t3, t5 and t6 (15 each); the misled arms on t1 to t3 (9 each); the stale arms on t1 and t2 (6 each); `subagent_rev` on t5 and t6 (6).

### What is measured

"Fixer input tokens" is what Claude Code reports for the fixing link, cached prompt tokens included. "Tool calls" are counted from Claude Code's transcripts by the harness, after the run (auto itself never reads transcripts). Cost is the whole run as Claude Code and auto report it.

## What this benchmark can't tell

- **Success rates.** The tasks are within reach of the fixer on its own, so this says little about whether KAT helps on tasks agents get wrong.
- **Other vendors.** Only Claude Code was signed in on the machine that ran it, so every link is Claude (haiku or sonnet). Handing findings from one vendor's agent to another's, which a subagent can't do and KAT is built for, was not measured.
- **A wrong claim inside a subagent's report.** A subagent's report can't be planted from outside, so how often a fixer follows a subagent's mistaken claim wasn't measured.
- **Stale findings,** this round (see above).
- **Size.** 8 runs per task for the headline ways, 3 for the others, on six small synthetic tasks. The misdirection rate (2 of 9 against 0 of 9) is a warning, not a measurement.

## Run it yourself

```sh
cargo build --release                       # from the repository root
sh docs/benchmarks/kat/run.sh               # the matrix in plan.txt, 6 runs at a time
sh docs/benchmarks/kat/run.sh plan_tools.txt 4
sh docs/benchmarks/kat/run.sh one t1_needle kat 1
sh docs/benchmarks/kat/summarize.sh         # results/runs.jsonl and results/summary.md
```

You need Claude Code signed in and `jq`. Each run copies the task into a fresh git repository outside the checkout, runs the arm with auto (`--json --tag kat-bench --max-cost 2`, run history in its own folder via `AUTO_HISTORY_DIR`), then runs the hidden check. `KAT_BENCH_CAP` changes the cost cap, `KAT_BENCH_WORK` the scratch folder, `KAT_BENCH_RESULTS` the results folder (default `results`; then `sh summarize.sh <folder>`). Runs stopped by an account's usage limit are detected, listed in `not-run.txt` and left out. None was, this time.

A lesson for flow authors: the benchmark's fix flows don't set `"must_edit": true`, so a fixer that only believes it saved its edit is caught by the hidden check alone. Set `must_edit` on flows whose job is to change files: auto then fails that attempt ("no target file was changed") and retries it.
