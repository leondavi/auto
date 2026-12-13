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

Not run yet.
