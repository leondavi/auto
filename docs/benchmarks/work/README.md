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

## Results

Not run yet.
