# Work benchmark

**On everyday agent work, does auto make the result better, and what does it cost? Compared with one agent working alone and with one agent that delegates to Claude Code subagents.**

Five tasks of three kinds: two research tasks, two code tasks and one automation task. Each has a hidden check that grades the result on a scale, not just pass or fail. Four ways of doing each task (arms), five runs of each: 100 runs.

The design, the hypotheses and the decision rule below were written and committed before any run was made. Results are added after the runs, next to them, and nothing above the results section was changed after the runs.

## Arms

| Arm | What runs | What it isolates |
|---|---|---|
| `single` | One Claude Code session does the task. | The baseline. |
| `subagent` | One Claude Code session that delegates part of the task to Claude Code subagents (its Agent tool), in the same pattern as `auto`. | The same organisation, done inside one session. |
| `auto_check` | One session, as `single`, plus auto's `check` (the task's own validator or test suite) and one retry that is told why the check failed. | What verification alone adds. |
| `auto` | auto's recommended setup for this kind of job (below). | What auto adds as a whole. |

`auto`, per kind of work:

| Kind | `auto` | `subagent` (same pattern, one session) |
|---|---|---|
| Research | A chain: an agent gathers the evidence and hands it on as a [KAT](../../architecture/kat.md) packet (every quote checked against its file); a second agent writes the answer, with the format check and one retry. | A subagent gathers the evidence; the session writes the answer. |
| Feature | A chain: an agent implements (tests as the check, one retry); a fresh agent reviews the change against the request and fixes gaps (tests as the check, one retry). | The session implements; a subagent reviews; the session fixes. |
| Bug fix | A chain: an agent investigates and hands on a KAT packet; a second agent fixes (tests as the check, one retry). | A subagent investigates; the session fixes. |
| Automation | One agent per file (`--each --jobs 4`), each output checked by the validator, one retry. | Four subagents, a quarter of the files each; the session checks them all. |

**Everything else is the same in every arm:** the repository, the task text, the model (Claude Sonnet, Claude Code's default effort), the allowed commands, the tools and the timeout. Every arm is started by auto (`--json`), so all are measured the same way. `single` and `subagent` use none of auto's features: auto runs `claude -p` once, with the same headless instructions every arm gets. The validators and test suites are in each repository and named in the task text, so every arm can run them. `auto` and `auto_check` differ only in that auto runs them, and retries when they fail.

## Tasks

| Task | Kind | The job | Graded by (hidden) | What makes it hard |
|---|---|---|---|---|
| `r1_vendor` | Research | Check four job-queue libraries against seven requirements, from 14 documents, and pick the one that meets them all. Write `answer.json` with a quote for every cell. | 29 points: each of the 28 cells, and the choice. | Four documents are out of date and contradict the current ones (a license changed, Windows support dropped, a size limit raised, telemetry made opt-in), and a 2025 comparison blog repeats all of them. |
| `r2_decisions` | Research | Answer eight questions about what a company decided, from 67 meeting notes and emails over a year. Cite the note that settles each. | 16 points: each answer, and each source. | Every answer changed during the year, or has a proposal, a draft or an email that looks like a decision. |
| `c1_discounts` | Feature | Add discounts on invoice lines to a small Python package, from a spec: parsing, rounding, totals, text and CSV output. | 16 hidden acceptance tests. The package's own tests must still pass. | Exact rounding and output formats, error cases, and a visible test the spec makes out of date. |
| `c2_ledger` | Bug fix | Three complaints about a bank-statement tool: wrong amounts, dates in the wrong month, duplicates. | 14 hidden tests. The package's own tests must still pass. | Each complaint has a tempting fix that passes the visible tests and fails a hidden one: dates where every row is ambiguous, and genuine same-day repeat purchases. |
| `a1_configs` | Automation | Convert 16 legacy INI service configs to JSON by a written schema. | 16 points: each output equal to the reference conversion. | Units, quoted values, inline comments, repeated keys, production overrides and unknown keys, a few per file. The validator checks only shape. |

Each check was confirmed before the runs to give full marks to a reference solution and few or none to the original repository or an empty attempt (`c1_discounts` 1/16, `c2_ledger` 5/14, `a1_configs` 0/16). For the research tasks, an answer that trusts the stale documents was confirmed to fail (`r1_vendor` 24/29, `r2_decisions` 12/16). For `c2_ledger`, the tempting fixes were confirmed to fail (11/14). Each task folder holds the repository (`repo/`), the task text, the hidden check, and for the code tasks the hidden tests and a reference solution. The research and automation repositories are generated by `gen.py`.

## Hypotheses

Quality is a run's score as a share of full marks.

- **H1, verification:** `auto_check` scores higher than `single`.
- **H2, organisation:** `auto` scores higher than `auto_check`: auto's setup adds something beyond verification.
- **H3:** `auto` scores higher than `subagent`.
- **H4:** `auto` scores higher than `single`.
- **H5, cost:** `auto` costs more per run than `single`.

**Decision rule.** A hypothesis about quality is supported only if, over all five tasks, the difference is in the predicted direction, its 95% confidence interval excludes zero, and its Holm-corrected p-value is below 0.05. Otherwise the result is reported as no evidence of a difference: auto's contribution is not shown, whatever the averages suggest. Each task weighs the same. The test is a two-sided permutation test that shuffles arm labels within each task, and the interval is a stratified bootstrap ([analyze.py](analyze.py)). Results per kind of work (research, code, automation) are reported, but they are secondary, with too few runs to decide on their own.

## Procedure

1. A pilot: one run of every task and arm (20 runs), to check that the harness, the tasks and the checks work with real agents. If a task has to change after the pilot, its pilot runs are discarded and the change is described here. Otherwise the pilot is repeat 1.
2. The rest: [plan.txt](plan.txt), repeats 2 to 5, four runs at a time. Each repeat runs every task and arm in a shuffled order, so a slow period or a rate limit doesn't fall on one arm.
3. Each run copies the task's repository into a fresh git repository outside this checkout, runs the arm, then runs the hidden check. A run stopped by the account's usage limit measures nothing: it is listed and left out, and run again.

[run.sh](run.sh) runs one plan line or a whole plan, and [measure.sh](measure.sh) reads each agent's Claude Code transcript (turns, context, tool calls). [analyze.py](analyze.py) writes `results/summary.md`.

## What this benchmark can't tell

- **Small, offline tasks.** Research here means reading a fixed set of local documents, so it can be graded. Web research is not tested.
- **One model family.** Only Claude Code was signed in on the benchmark machine, so every agent is Claude Sonnet.
- **Five runs per task and arm.** That is enough to see a large difference, not a small one. Where the decision rule finds no difference, a small one may still exist.
- **The prompts are ours.** Each arm's prompt follows the pattern it represents, but a better-written subagent prompt, or a different auto setup, could do better.

## Run it yourself

Needs auto, Claude Code signed in, `python3` and `jq`.

```bash
sh docs/benchmarks/work/run.sh docs/benchmarks/work/plan-pilot.txt 4   # the pilot
sh docs/benchmarks/work/run.sh docs/benchmarks/work/plan.txt 4         # everything
sh docs/benchmarks/work/run.sh one c2_ledger auto 1                    # one run
python3 docs/benchmarks/work/analyze.py                                # results/summary.md
```

`AUTO` picks the auto binary (default: the one on your PATH), and `WORK_BENCH_CAP` the spending cap per run (default $5).

## Amendment 1: Haiku instead of Sonnet (after the pilot, before any other run)

**What the pilot showed.** With every agent on Sonnet, 19 of the 20 pilot runs got full marks, and `single` got full marks on all five tasks ([results-pilot-sonnet/summary.md](results-pilot-sonnet/summary.md)). The only miss was a `subagent` run on `c2_ledger` (12/14). At that ceiling no arm can score higher than one agent alone. The benchmark can't show whether auto adds quality, only what it costs: here 1.0–3.2 times as much as `single` per run.

**The change.** Every agent, subagents included, is Claude Haiku (`"model": "haiku"` in [auto.config.json](auto.config.json) and in the subagent prompts). Nothing else changes: not the tasks, checks, prompts, arms, hypotheses, decision rule or plan. A cheaper model, one that can fail these tasks, is where checks and structure have room to matter, and it is a realistic choice for routine work.

**Procedure from here.** A Haiku pilot of 20 runs, as before. If `single` still gets full marks on most tasks, the tasks are made harder, described in a second amendment, and the pilot runs again. Otherwise the Haiku pilot is repeat 1 and `plan.txt` repeats 2–5 follow. The Sonnet pilot is kept as its own result: five tasks, one run per arm, no tests.

## Amendment 2: harder tasks, lowest effort, ten repeats (after the Haiku pilot, before any other run)

**What the Haiku pilot showed.** 19 of 20 runs got full marks, again including every `single` run ([results-pilot-haiku/summary.md](results-pilot-haiku/summary.md)). The only miss was an `auto` run on `c2_ledger` (13/14). Per amendment 1, the tasks are made harder.

**Harder tasks.** The same kinds of work, with more of it and more of the same kinds of traps:

| Task | Before | Now | Full marks |
|---|---|---|---|
| `r1_vendor` | 4 libraries x 7 requirements, 14 documents | 6 x 10, 19 documents. The new requirements (TLS, delayed jobs, Prometheus metrics) and libraries each have a current document that contradicts an older one: a library whose README promises monthly releases but last released in March 2025, one reviewed as at-least-once that is now at-most-once, and delayed jobs a website still lists after 4.0 removed them. | 61 |
| `r2_decisions` | 8 questions, 67 notes and emails | 16 questions, 104. Each new question has an initial decision, a rejected proposal, a draft or an email that looks like a decision, and a later decision that reverses the first. | 32 |
| `c1_discounts` | Line discounts | Plus discount codes (a codes file, case-insensitive matching, expiry by the invoice's date, tax after the code) and currencies without cents (JPY, KRW: whole units, no decimals, in every output). | 24 hidden tests |
| `c2_ledger` | 3 complaints | 5: plus amounts in parentheses, and months with no transactions missing from the summary (including across a year end). | 18 hidden tests |
| `a1_configs` | 16 configs | 40: the 16, and 24 generated with random combinations of the same edge cases. Each generated config's expected output is built from the values it was generated from, and must equal the reference converter's output: two independent derivations. | 40 |

Each check was confirmed again at both ends: a reference solution gets full marks, and the original repository, an empty attempt or the stale answers do not (`r1_vendor` 58/61 when the three new traps are believed; `r2_decisions` 28/32 with four reversed decisions taken at their first value; `c1_discounts` 1/24; `c2_ledger` 5/18; `a1_configs` 0/40).

**Lowest effort.** Every agent runs at Claude Code's lowest effort, `--effort low`, at the user's request. Auto-compaction is set to the smallest window Claude Code allows, `--autocompact 100000` ([auto.config.json](auto.config.json)).

**Ten repeats.** 10 runs per task and arm instead of 5, since a low-effort Haiku run costs about two cents: [plan.txt](plan.txt), 200 runs. The pilot is repeat 1 unless a task changes again.

Nothing else changes: the arms, prompts, hypotheses and decision rule above stand.

# Part 2: the main agent's context

**Does auto keep the main agent's context small, and does that make its work better?** A main agent gets a long job of many similar parts: ten service logs to triage, or ten large modules to migrate. It either does the whole job in its own context, or hands each part to a worker and keeps only the worker's short reply. Added with amendment 2, and designed and committed before any of its runs.

## Arms

| Arm | The per-part work is done by |
|---|---|
| `inline` | The main agent itself: every log or module passes through its context. |
| `subagent` | One Claude Code subagent per part, started with its Agent tool. Only each subagent's report enters the main context. |
| `auto` | One auto agent per part: the main agent runs one command (`auto triage_log --path 'logs/*.log' --each --jobs 4 --json`, or `auto migrate_module ... --each`) and reads the JSON report. For the migration, each module is checked by the repository's checker, with one retry. |

The subagents and the auto agents get the same instruction text, word for word ([prompts/](prompts/)), ending with a one-line result (`SERVICE=… CAUSE=… FIRST_FAILURE_UTC=…`, or `MODULE=… CALL_SITES=…`). Every agent is Claude Haiku at `--effort low` with auto-compaction at 100k, and every arm of a task gets the same repository, task text, allowed commands and timeout. Every arm also gets a 10-minute limit for one shell command, since a nested auto run takes minutes and Claude Code's default limit is 2.

## Tasks

| Task | The job | Graded by (hidden) | What tests the main context |
|---|---|---|---|
| `x1_triage` | Ten services had an outage. Their logs total 3 MB, in four formats and two time zones. Find each one's root cause and first permanent failure as a runbook defines them, apply the runbook's config change per cause, and write a report by conventions given at the start (exact header, alphabetical order, UTC times, actions copied exactly). | 33 points: cause (10), time in UTC (10), config right (10), conventions (3). | The conventions and the runbook's rules come first; ten logs of evidence come after. |
| `x2_rollout` | Migrate ten modules (9,200 lines) to a new pricing API, in four call shapes. Rules given first: leave `shop/legacy/` untouched, start each migrated module with `# prices: v2`. Then write a report with each module's exact number of call sites. | 22 points: each module migrated exactly (10), each legacy module untouched (2), each count right (10). | The two rules come first; reading all ten modules fills a 100k context. |

The checks were confirmed with a reference solution (33/33, 22/22) and against the original repository (3/33, 2/22). `x1_triage`'s truth was confirmed by re-deriving every cause and time from the logs with an independent script.

## What is measured

Quality, as in Part 1. The **main agent's context**, from its own Claude Code transcript: its peak context, its growth past the first turn, the tokens it re-read over all its turns, and its compactions (full and micro). Cost includes every worker, the nested auto runs included.

## Hypotheses

- **C1:** the main agent's peak context is smaller with `auto` than `inline`.
- **C2:** `auto` scores higher than `inline`.
- **C3:** `auto` against `subagent`, for quality and for the main agent's peak context: no direction predicted (two-sided).

Same decision rule as Part 1: supported only if the 95% interval excludes zero and the Holm-corrected p (across these four comparisons) is below 0.05. Each task weighs the same.

## Procedure

10 runs per task and arm ([plan2.txt](plan2.txt), 60 runs), after a pilot of one run per task and arm. Same harness: `sh run.sh plan2.txt 4`.

# Amendment 3: no more hardening; an equivalence test (after the second pilot, before the main runs)

**What the pilot showed** (26 runs, [results/](results/) repeat 1). 23 of the 26 runs got full marks. In Part 1, `single` got full marks on all five harder tasks again, and the three misses were `auto_check` on `r1_vendor` (58/61), `subagent` on `a1_configs` (39/40) and `auto` on `c2_ledger` (15/18). In Part 2 every arm got full marks on `x1_triage` and `x2_rollout`, and the nested auto runs worked: the main agent's peak context on `x1_triage` was 23.6k tokens with `auto`, 34.2k with `subagent` and 67.9k `inline` (with one compaction).

**A departure from amendment 1.** Amendment 1 said to make the tasks harder again if `single` still got full marks on most of them. We don't. After two rounds, tuning the tasks until some arm fails would choose tasks for the difference they produce: the bias pre-registration is meant to prevent. The tasks stay as amendment 2 left them, and the pilot is repeat 1.

**An equivalence test, so that "no contribution" can be shown too.** For each primary quality comparison (Part 1's four, Part 2's two), the arms are called **equivalent** if the 90% confidence interval of the difference lies within ±5 percentage points. That is a two one-sided tests procedure at 0.05, with a margin of 5 points chosen as the smallest difference worth paying for. So each quality hypothesis ends in one of three verdicts: a difference (the amendment 1 decision rule), equivalence within ±5 points, or neither (inconclusive). [analyze.py](analyze.py) reports all of them.

Everything else stands: tasks, arms, prompts, hypotheses, the decision rule for differences, 10 repeats ([plan.txt](plan.txt), [plan2.txt](plan2.txt)).

# Amendment 4: Part 2's inline and subagent arms run again, without auto (after the main runs)

**The flaw.** For the arms to match, every Part 2 arm had the same allowed commands, `auto triage_log *` or `auto migrate_module *` included. auto's headless instructions tell the agent which commands it may run. So the `inline` and `subagent` agents could see that auto was there, and in 5 of the 10 `x2_rollout` `inline` runs, the agent used it: it ran `auto migrate_module` itself instead of migrating the modules in its own context. No other non-auto run did. Those runs measure a different arm, so the comparison is broken. The fault is in the design, not in the agents.

**The fix.** Only the `auto` arms may run auto: the `inline` and `subagent` flows lose those allowed commands (`x2_rollout` keeps its module checker for every arm). All 40 `inline` and `subagent` runs of Part 2 run again ([plan-part2-rerun.txt](plan-part2-rerun.txt)), and the `auto` arms' runs stand. The first runs are kept in [results-part2-first/](results-part2-first/) and reported, as an observation, not a test.

This was found after the main runs. It changes no hypothesis, test or task. It only restores what the design said: arms that differ in how the work is organised.

## Results

260 runs on 2026-12-13: Part 1, 200 (5 tasks x 4 arms x 10), and Part 2, 60 (2 x 3 x 10). auto 0.3.3, Claude Code 2.1.319, every agent `claude-haiku-5-5` at `--effort low`. No run was stopped by a usage limit. Agent spend: $6.67 for these runs. With the two pilots and the 40 Part 2 runs set aside (amendment 4), $12.02 over 340 runs. Every table: [results/summary.md](results/summary.md).

### The short answer

- **auto adds no quality to work one agent already does well, and that is now shown, not just not found.** On all five Part 1 tasks, every comparison of quality is equivalent within ±5 percentage points. In fact every 90% interval lies within ±2 points. A low-effort Haiku session alone got full marks in 48 of 50 runs. Neither auto's checks, nor its chains and KAT findings, nor one agent per file moved that.
- **auto doubles the cost of such work.** $0.031 a run against $0.015 alone. Its checks cost nothing extra when they pass. The chains, and one agent per file, cost the extra.
- **auto keeps the main agent's context small: the clearest effect measured.** When a main agent hands each part of a long job to auto and reads only the report, its peak context is 22–24k tokens instead of 35–64k, and the tokens it re-reads over the job fall by 70–80% (62k against 343k for the log triage, 65k against 222k for the migration). That is smaller than with Claude Code subagents too (-8.8k peak, and a quarter of the re-reading). The main agent doing the log triage itself had to compact its context in every run; with auto it never did.
- **At these sizes, a smaller main context did not change quality.** The main agent working inline still got full marks in all 20 runs, compaction and all. The benefit shows in tokens, turns and headroom, not in this benchmark's scores. Expect it to matter when the work outgrows the window, which this benchmark didn't reach.

### Part 1: hypotheses

| | Hypothesis | Difference in quality (95% CI) | Holm p | 90% CI | Verdict |
|---|---|---|---|---|---|
| H1 | `auto_check` > `single` | -0.2 pp (-0.8 to 0.2) | 1.000 | -0.7 to 0.2 | Not supported. **Equivalent** within ±5 pp. |
| H2 | `auto` > `auto_check` | +0.1 pp (-0.7 to 0.7) | 1.000 | -0.6 to 0.7 | Not supported. **Equivalent.** |
| H3 | `auto` > `subagent` | +0.6 pp (-0.5 to 1.8) | 1.000 | -0.3 to 1.6 | Not supported. **Equivalent.** |
| H4 | `auto` > `single` | -0.1 pp (-0.9 to 0.4) | 1.000 | -0.7 to 0.4 | Not supported. **Equivalent.** |
| H5 | `auto` costs more than `single` | +$0.016 a run (0.015 to 0.017) | p < 0.001 | | **Supported.** |

| Arm | Quality | Full marks | Cost per run | Wall | Agents per run |
|---|---|---|---|---|---|
| single | 100% | 48/50 | $0.015 | 57 s | 1.0 |
| subagent | 99% | 45/50 | $0.024 | 83 s | 2.7 |
| auto_check | 100% | 45/50 | $0.015 | 57 s | 1.0 |
| auto | 100% | 48/50 | $0.031 | 78 s | 9.7 |

The cost difference is largest for the automation task, where `auto` runs 40 agents, one per config: $0.066 a run against $0.020 for one agent doing all 40. For research and code, a chain costs about $0.009 more per run than one agent.

**What the misses were**, all 14 of them. Every arm missed in at least one of these ways:

- `r1_vendor`, 6 runs: Haiku read "messages of at least 1 MB can be sent" as failed by libraries that accept 2–5 MB (5 runs, in all four arms), or read "Windows Server 2016 or later" as excluding 2022 (1 `subagent` run).
- `r2_decisions`, 3 runs (`single`, `auto_check` twice): took Pingly, the SMS provider chosen in May, missing the August email that switched to Kestrel.
- `c2_ledger`, 3 runs (`subagent` twice, `auto` once): each fixed the amounts by adding a decimal mark per bank to the config. That is a reasonable design, and the end-to-end tests pass. But three hidden tests call `parse_amount("1,234.50")` without the bank's setting, and fail. Without those three tests, two of the three runs get full marks, and the third misses one test (it merges genuine repeat purchases). This is a limit of the grader, reported and not corrected after the fact.
- `c1_discounts`, 1 run (`auto_check`): treated a code as expired on its expiry date.
- `a1_configs`, 1 run (`subagent`): one subagent missed a production override (40 configs, 4 subagents).

### Part 2: hypotheses

| | Hypothesis | Measured | Holm p | Verdict |
|---|---|---|---|---|
| C1 | `auto`'s main agent peaks lower than `inline`'s | -26.6k tokens (95% CI -27.3 to -25.8) | p < 0.001 | **Supported.** |
| C2 | `auto` scores higher than `inline` | 0.0 pp (every run got full marks) | 1.000 | Not supported. **Equivalent** within ±5 pp. |
| C3 | `auto` against `subagent`, main peak context | -8.8k tokens (-10.1 to -7.3) | p < 0.001 | auto's main context is **smaller**. |
| C3 | `auto` against `subagent`, quality | +4.5 pp (0.0 to 13.6) | 1.000 | **Inconclusive:** no difference shown, and not shown equivalent. |

| Task | Arm | Quality | Main peak context | Main tokens re-read | Main turns | Main compactions | Cost per run |
|---|---|---|---|---|---|---|---|
| x1_triage | inline | 100% | 64.0k | 343k | 9.6 | 1.0 | $0.027 |
| x1_triage | subagent | 91% | 32.3k | 247k | 9.9 | 0 | $0.046 |
| x1_triage | auto | 100% | **23.8k** | **62k** | 3.3 | 0 | $0.047 |
| x2_rollout | inline | 100% | 35.0k | 222k | 9.5 | 0 | $0.015 |
| x2_rollout | subagent | 100% | 31.2k | 315k | 12.7 | 0 | $0.051 |
| x2_rollout | auto | 100% | **22.1k** | **65k** | 4.0 | 0 | $0.064 |

- **Why auto's main context is smaller than with subagents.** The `auto` main agent makes one call that runs all ten workers and returns one report, so it needs three or four turns. The `subagent` main agent starts and waits on ten subagents, needing ten to thirteen turns, and re-reads its growing conversation on each. Hence a quarter of the re-reading, not just a lower peak.
- **The one Part 2 miss** was a `subagent` run on `x1_triage` (3/33): the main agent ended its session while its last subagent was still running, before it applied the config or wrote the report.
- **The cost of a small main context:** `auto` cost $0.034 more per run than `inline` (1.7 to 4.3 times as much) and $0.007 more than `subagent`. Ten worker agents each read the task's instructions again.

### An observation from the set-aside runs

When auto was among its allowed commands (amendment 4's flaw), the `inline` main agent on `x2_rollout` chose to run `auto migrate_module` itself in 5 of 10 runs, without being told to ([results-part2-first/](results-part2-first/)). In those runs its peak context was 22–36k tokens, against 37–40k in the five that migrated inline. The `x1_triage` agents never did. It is not a test, but it shows an agent reaching for auto when the work is many similar files.

### What this means for using auto

- Don't use auto to make a capable model better at a job it already does well in one session: it won't, and it costs about twice as much.
- Use auto to keep a main agent's context small during long, many-part work. It cut the main agent's peak context by a third to two thirds, and its re-reading by 70–80%. That leaves room for the rest of the session, and avoids compaction.
- Checks cost nothing when they pass, and they caught real slips. In 3 of the 50 `auto` runs a check failed (a malformed config output twice, a failing test once), the retry was told why, and the run ended with full marks. No `auto_check` run ever failed its check, and `single` made no such slips on those tasks, so the checks rescued runs without changing the averages. Every miss that remained passed its visible check: the hidden checks were stricter than the validators and test suites a check can run, which is the usual situation in real use.

# Amendment 5: Part 2b, two more long jobs (after the results above, before any of its main runs)

**Why.** Part 2's clearest result was that a main agent which hands each part of a long job to auto keeps a small context. That was shown on two kinds of job, log triage and module migration. Part 2b asks the same question on two different kinds of work: code with tests, and documents. Nothing above changes, and Part 2b's runs are analysed apart from Part 2's.

## Tasks

| Task | The job | Graded by (hidden) | What tests the main context |
|---|---|---|---|
| `x3_bugs` | Ten modules of a utility package (about 840 lines and 27 KB each, 270 KB in all) have one bug each, and one visible test per module fails. The failing test calls a module's public function; the bug sits in a helper it calls, several hundred lines further down. Rules given first: don't change `tests/`, fix each bug in the function that is wrong, don't special-case the tests' inputs. Then write `FIXES.md` naming the function fixed in each module. | 22 points: each module's hidden tests pass (10), the function named in `FIXES.md` is the one with the bug (10), `tests/` untouched (1), the report's exact header and alphabetical order (1). | Each bug needs its module read: the failing assertion names only the public function. |
| `x4_contracts` | Twelve supplier contracts (about 26 KB each, 320 KB in all, mostly boilerplate) are reviewed against a six-rule policy: liability cap, payment terms, renewal notice, data location, governing law, termination for convenience. For each: the annual fee in euros, the rules it breaks, and its status in `register.json`. Then write `REVIEW.md` by conventions given at the start (exact header, alphabetical order, fee as digits, rule codes in ascending order or `none`). | 39 points: each contract's fee (12), its exact set of broken rules (12), its register entry (12), conventions (3). | The policy and the conventions come first; twelve contracts of evidence come after, together more than the 100k auto-compaction window. |

**The traps, so that a careless reading scores less than full marks.** In `x3_bugs`, each bug has a tempting fix where it shows: patching the public function's output (adding a rounding fudge, sorting the result, skipping a weekend after the fact, reversing a list twice). The tempting fix passes the visible test. The hidden tests also test the helper directly and try other inputs, so it fails. One helper (`page_bounds`) has a second condition in its docstring that the visible test doesn't reach. In `x4_contracts`, signed amendments at the end of seven contracts replace clauses: a fee rise that makes a fixed liability cap too low, a data location moved out of the EU, a payment term shortened, a law clause fixed, a renewal notice shortened. Two contracts have a draft amendment, never signed, that would fix a breach. Four state a monthly fee, which counts twelve times, and four add a one-off onboarding fee, which doesn't count. Three mention the Supplier's standard terms (seven days, English law) in the recitals, which don't set terms. Day counts are written as words and digits, among many other day counts in the boilerplate (cure periods, notices, late-payment reminders).

**Hidden material.** As with every task, the harness copies only `repo/` into the run's folder. `x3_bugs/` also holds `hidden/` (the hidden tests), `solution/` (the reference solution: the fixed package and its `FIXES.md`) and `tempting/` (the tempting fixes, used only to confirm the grader). `x4_contracts/` also holds `truth.json` (from the generator's terms, as amended), `stale.json` (the answer of a reader who misses the amendments and the monthly fees) and `reference.py`, a reference solution that derives every answer from the contract text alone: it applies the signed amendments in order, skips the drafts and applies the policy. Both repositories are generated by `gen.py`, deterministically.

**What was confirmed before the pilot:**

| Task | Attempt | Score |
|---|---|---|
| `x3_bugs` | The original repository | 1/22 (`tests/` untouched) |
| `x3_bugs` | The reference solution | 22/22 |
| `x3_bugs` | The tempting fixes, which pass the whole visible suite, with a report naming the public functions | 2/22 |
| `x3_bugs` | The tempting fixes, with a report naming the right helpers | 12/22 |
| `x3_bugs` | The reference solution, but `page_bounds` fixed only halfway | 21/22 |
| `x3_bugs` | The reference solution, with a visible test edited | 21/22 |
| `x4_contracts` | The original repository | 0/39 |
| `x4_contracts` | `reference.py`, from the contract text | 39/39 (it agrees with `truth.json` on every contract) |
| `x4_contracts` | Amendments ignored and monthly fees taken as annual (`stale.json`) | 26/39 |
| `x4_contracts` | Everything right, except the two unsigned drafts believed | 35/39 |
| `x4_contracts` | Everything right, except the recitals believed | 34/39 |
| `x4_contracts` | Everything right, except monthly fees taken as annual | 35/39 |
| `x4_contracts` | Every contract compliant, no fees | 9/39 |
| `x4_contracts` | Right answers in the wrong format (`P5,P1`, `-`) | 35/39 |

## Arms, prompts and measurement

The same three arms as Part 2, organised the same way and measured the same way (main agent's peak context, growth, tokens re-read, turns and compactions, plus quality and cost, nested auto runs included). The flows follow the Part 2 pattern: `bugs_inline` / `bugs_subagent` / `bugs_auto` with the unit flow `fix_module`, and `contracts_inline` / `contracts_subagent` / `contracts_auto` with the unit flow `review_contract`. The subagents and the auto agents get the same instruction, word for word ([prompts/fix_one.md](prompts/fix_one.md), [prompts/review_one.md](prompts/review_one.md)). Each ends with a one-line result (`MODULE=… FUNCTION=…`, or `CONTRACT=… ANNUAL_FEE_EUR=… VIOLATIONS=…`). As in `x2_rollout`, each auto unit of `x3_bugs` is checked by its module's visible tests (`python3 tools/test_module.py <module>`), with one retry. Every `x3_bugs` arm may run the test commands. As in `x1_triage`, a contract reviewer only reads. Per amendment 4, only the `auto` arms may run auto. Every agent is Claude Haiku at `--effort low`, with auto-compaction at 100k ([auto.config.json](auto.config.json), unchanged).

[run.sh](run.sh) learned the two new kinds (`bugs`, `contracts`) and the two unit flows. [analyze.py](analyze.py) reports them as their own Part 2b section. The Part 2 section's code was moved into a function, and `results/summary.md` regenerates byte for byte.

## Hypotheses

The Part 2 hypotheses, restated for these two tasks and tested on them alone. Each task weighs the same, and Holm's correction runs across these four comparisons:

- **C1b:** the main agent's peak context is smaller with `auto` than `inline`.
- **C2b:** `auto` scores higher than `inline`.
- **C3b:** `auto` against `subagent`, for quality and for the main agent's peak context: no direction predicted (two-sided).

Same decision rule as Part 1 for a difference, and amendment 3's equivalence test (90% CI within ±5 pp) for quality.

## Procedure

1. A pilot, one run of each task and arm ([plan-pilot-part2b.txt](plan-pilot-part2b.txt), 6 runs), kept in [results-pilot-part2b/](results-pilot-part2b/). It is not counted as repeat 1.
2. The main runs: [plan-part2b.txt](plan-part2b.txt), 10 repeats of each task and arm (60 runs), shuffled within each repeat, into their own folder:

```bash
WORK_BENCH_RESULTS=docs/benchmarks/work/results-part2b \
  sh docs/benchmarks/work/run.sh docs/benchmarks/work/plan-part2b.txt 4
python3 docs/benchmarks/work/analyze.py docs/benchmarks/work/results-part2b
```

The nested `auto` that a main agent runs is the one on `PATH`, so `PATH` and `AUTO` should name the same build. The pilot used auto 0.3.7-dev (18715d2, this branch's base), not the 0.3.3 of Parts 1 and 2, so Part 2b's numbers are not tested against Part 2's. That build names files of 32 KB or more in each agent's prompt. No file in these two tasks is that large, so it changes nothing here.

## Pilot (2026-12-15)

6 runs, auto 0.3.7-dev (18715d2), Claude Code 2.1.319, every agent `claude-haiku-5-5` at `--effort low`. Agent spend: $0.48. Every table: [results-pilot-part2b/summary.md](results-pilot-part2b/summary.md).

| Task | Arm | Score | Main peak context | Main tokens re-read | Main turns | Main compactions | Workers | Cost | Wall |
|---|---|---|---|---|---|---|---|---|---|
| x3_bugs | inline | 22/22 | 128.2k | 193k | 6 | 2 | 0 | $0.157 | 53 s |
| x3_bugs | subagent | 22/22 | 32.6k | 268k | 10 | 0 | 11 | $0.037 | 22 s |
| x3_bugs | auto | 22/22 | **24.9k** | **98k** | 5 | 0 | 10 | $0.045 | 31 s |
| x4_contracts | inline | 39/39 | 128.6k | 181k | 5 | 2 | 0 | $0.158 | 52 s |
| x4_contracts | subagent | 39/39 | 32.0k | 106k | 5 | 0 | 12 | $0.037 | 33 s |
| x4_contracts | auto | 39/39 | **30.1k** | 106k | 5 | 0 | 12 | $0.046 | 42 s |

- **The harness, the graders and the measurement work end to end.** Every run ended with auto exit 0 and was graded. Each `auto` run's nested run was found and its ten or twelve workers measured, and every subagent's transcript was measured too.
- **These tasks do fill the main context, unlike Part 2's.** The `inline` main agent read every module or contract whole. It peaked at 128k tokens and compacted twice on both tasks, against 64k and 35k for Part 2's `inline` arms. With `auto` its peak was 25–30k, and with subagents 32–33k.
- **Every run got full marks.** At this size, low-effort Haiku still got everything right after two compactions, as in Part 2. One run per cell decides nothing.
- **Inline cost the most here, which is new.** A 128k context re-read over several turns cost $0.16 a run, against $0.04–0.05 for ten or twelve small workers. In Part 2, `inline` was the cheapest arm.
- A side note: the `x3_bugs` `subagent` main agent started one empty subagent by mistake and said so in its reply (11 workers for 10 modules).

No task changed after the pilot.

## Part 2b results (auto 0.3.9, 2026-12-16)

The full plan: 60 runs (2 tasks × 3 arms × 10), Haiku 5.5 at low effort, Claude Code 2.1.319. Results: [results-part2b-039/summary.md](results-part2b-039/summary.md).

| Task | Arm | Quality | Full marks | Main agent's peak context | Compactions | Main tokens re-read | Cost per run |
|---|---|---|---|---|---|---|---|
| Ten bugs (`x3_bugs`) | inline | 89% | 5/10 | 128.9k | 2.1 | 213k | $0.166 |
| | subagent | 100% | 10/10 | 27.3k | 0 | 126k | $0.035 |
| | auto | 100% | 10/10 | **25.4k** | 0 | **103k** | $0.046 |
| Twelve contracts (`x4_contracts`) | inline | 89% | 7/10 | 129.3k | 1.9 | 173k | $0.160 |
| | subagent | 100% | 10/10 | 39.8k | 0 | 268k | $0.041 |
| | auto | 100% | 10/10 | **26.9k** | 0 | **82k** | $0.046 |

- **These jobs fill a context.** Doing every part itself, the main agent peaked at about 129k tokens and compacted about twice a run, and its quality fell: 12 of 20 runs got full marks. One bugs run scored 1 of 22 and one contracts run 0 of 39.
- **Handing the parts to auto kept the main agent smallest and got full marks in all 20 runs.** Quality was higher than inline (+11.1 points, 95% CI 1.1 to 25.5, Holm p = 0.006) and the same as with subagents (equivalent within ±5 points). The main agent's peak was 103k tokens lower than inline and 7k lower than with subagents, and it re-read less than half as much as with subagents.
- **Subagents were slightly cheaper:** $0.008 a run: each auto worker is a full agent session with its own start-up, while a subagent's is smaller. Both cost about a quarter of doing everything inline.

## Parts 1 and 2 on auto 0.3.9 (2026-12-16)

Parts 1 and 2, unchanged ([plan.txt](plan.txt) and [plan2.txt](plan2.txt), 260 runs), on auto 0.3.9 with Claude Code 2.1.319, so that every number this benchmark reports comes from the same version. Results: [results-039/summary.md](results-039/summary.md).

**Part 1, five everyday tasks (200 runs)**

| Arm | Quality | Full marks | Cost per run |
|---|---|---|---|
| single | 100% | 46/50 | $0.015 |
| subagent | 99% | 45/50 | $0.024 |
| auto_check | 100% | 46/50 | $0.015 |
| auto | 99% | 47/50 | $0.032 |

Every comparison is equivalent within ±5 points (auto against single: −0.6 points, 90% CI −1.3 to 0.1; against subagent: +0.2, −0.9 to 1.2). auto cost about twice as much as one agent, and its check cost nothing extra (`auto_check` and `single` both $0.015).

**Part 2, two long jobs (60 runs)**

| Task | Arm | Quality | Main agent's peak context | Main tokens re-read | Cost per run |
|---|---|---|---|---|---|
| Ten service logs (`x1_triage`) | inline | 100% | 39.2k | 240k | $0.015 |
| | subagent | 91% | 35.0k | 257k | $0.043 |
| | auto | 100% | **25.9k** | **72k** | $0.051 |
| Ten modules (`x2_rollout`) | inline | 100% | 42.2k | 370k | $0.020 |
| | subagent | 100% | 29.1k | 230k | $0.051 |
| | auto | 100% | **23.0k** | **70k** | $0.065 |

auto's main agent peaked 16.2k tokens lower than inline and 7.6k lower than with subagents, and re-read less than a third as much as either. Quality was equivalent to inline; against subagents it couldn't be shown equivalent, because one subagent run of `x1_triage` scored 3 of 33. No arm compacted at these sizes; Part 2b's larger jobs are where doing it all inline fills the context.

