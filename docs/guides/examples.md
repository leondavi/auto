# Examples

Four real setups, from a two-minute first flow to jobs that would otherwise take an afternoon or keep someone watching all day. Each one uses only the features described in [the flow format](../technical/flow-format.md) and [chains](chains.md).

- [1. Your first flow, in two minutes](#1-your-first-flow-in-two-minutes)
- [2. Migrate a whole test suite, file by file](#2-migrate-a-whole-test-suite-file-by-file-while-you-do-something-else)
- [3. From bug report to a tested fix, with your approval in the middle](#3-from-bug-report-to-a-tested-fix-with-your-approval-in-the-middle)
- [4. Triage new tickets all day, with no agent waiting](#4-triage-new-tickets-all-day-with-no-agent-waiting)

More ideas: [Chains](chains.md) has recipes for validators, schema checks, approval gates and blind grading, and [the agent guide](../../agent_start_here.md#3-compose-most-workflows-are-a-chain-of-flows) lists more.

## 1. Your first flow, in two minutes

**The job:** add missing docstrings to a Python file, a chore you would otherwise explain again every time.

```bash
auto new add_docstrings
```

This writes an empty flow and prompt into your auto folder. Fill in the prompt, `prompts/add_docstrings.md`:

```markdown
---
description: Add docstrings where they are missing
---
Add a short docstring to every public function and class in {{path}} that lacks one.
Say what it does and what it returns, in one or two sentences. Don't change any code.
```

Then tell the flow, `flows/add_docstrings.json`, that a successful run must change the file:

```json
{
  "description": "Add missing docstrings to a Python file",
  "prompts": ["add_docstrings"],
  "tools": ["read", "edit"],
  "must_edit": true
}
```

`tools` is the least the agent needs: it can read and edit files, and loads nothing else (no shell, web, subagents, or your MCP servers). That's safer, and with Claude Code each turn starts about 13k tokens lighter.

Preview it, then run it:

```bash
auto add_docstrings --path billing.py --dry-run   # prints the exact prompt and agent command
auto add_docstrings --path billing.py
```

```text
✓ add_docstrings 1 of 1 ok · 24.1s
```

That's a reusable command. Run it on a whole folder with `--path 'src/**/*.py' --each`, or with another agent with `--brand codex`.

## 2. Migrate a whole test suite, file by file, while you do something else

**The job:** move 60 test files from `unittest` to plain `pytest`. By hand, that's a day of careful, repetitive edits. One agent session on all 60 files at once runs out of context and stops checking its work. As a flow, every file gets its own fresh agent, is verified by its own tests, and is retried with the failure in hand.

`flows/unittest_to_pytest.json`:

```json
{
  "description": "Convert one unittest file to plain pytest, keeping every test",
  "prompts": ["unittest_to_pytest"],
  "skills": ["our-testing-style"],
  "files": ["tests/**/test_*.py"],
  "must_edit": true,
  "tools": ["read", "edit", "shell"],
  "allow_commands": ["python -m pytest *"],
  "check": "python -m pytest -q {{path}}",
  "retries": 1,
  "fallback": ["codex"],
  "timeout": 900
}
```

`prompts/unittest_to_pytest.md`:

```markdown
---
description: Convert a unittest file to pytest
---
Convert {{path}} from unittest to plain pytest: test functions instead of TestCase
classes, bare `assert` instead of `self.assert*`, fixtures instead of setUp/tearDown.
Keep every test and every assertion; never change what is being tested.
When you're done, run `python -m pytest -q {{path}}` and fix anything that fails.
```

Run it over every test file, four at a time, with a spending cap and a tag to find it later:

```bash
auto unittest_to_pytest --each --jobs 4 --max-cost 15 --tag pytest-migration
```

```text
  ✓ test_billing.py   claude · 41.3s
  ✓ test_invoices.py  codex · 77.9s
  ✗ test_legacy_io.py  agent reported failure: patches a module global that two other files rely on
  …

✗ unittest_to_pytest 59 of 60 ok · 1412.6s · 2100k / 96k tokens · $11.8200

  fix it, then continue (the 59 that worked are kept):
    auto resume 20261203-091207-2218840-5c1e
  add --note "…" to tell the agent what to do differently
  or, if you fixed the files by hand, check them without running the agent:
    auto resume 20261203-091207-2218840-5c1e --recheck
```

Decide how that global should be handled, then finish the last file without paying again for the other 59:

```bash
auto resume --note "move the global into a fixture in conftest.py; the other two files can use it"
```

The agent on `test_legacy_io.py` is told why it stopped last time and what you decided. The 59 finished files are kept as they are.

What auto did for you along the way:

- **Ran each file's own tests** (`check`). A conversion that breaks a test isn't reported as done.
- **Retried with the evidence.** When a check failed, the next attempt got pytest's output. After two tries, `codex` took over.
- **Refused silent no-ops.** `must_edit` fails a file the agent didn't actually change.
- **Stopped honestly.** The agent couldn't safely convert one file, so it said why instead of guessing, and auto told you how to continue.
- **Kept what worked.** `auto resume` runs only the file that failed, with its failure and your note. Fixed it yourself? `--recheck` runs its tests without an agent.
- **Stayed within budget.** `--max-cost 15` caps the whole run, and every run is searchable by its tag on the dashboard.

The same flow works for any file-by-file job: JavaScript to TypeScript, one logging library to another, adding type hints, translating docs.

## 3. From bug report to a tested fix, with your approval in the middle

**The job:** a bug report comes in. Someone reads the logs, finds the cause, writes a fix and a regression test, and then writes the pull request. A **chain** runs these as separate, checked steps. It **pauses for your approval** of the diagnosis before any code changes, and uses a cheaper model for the write-up.

`flows/fix_issue.json`, a chain of three small flows:

```json
{
  "description": "Diagnose a bug, fix it with a regression test, write the PR text",
  "chain": [
    { "flow": "diagnose", "check": "test -f {{out}}/APPROVED" },
    "implement_fix",
    { "flow": "write_pr", "brand": "claude", "model": "haiku" }
  ],
  "vars": {
    "issue": { "required": true, "description": "the bug report, in words" },
    "out": { "default": "fixes/latest", "path": true, "description": "folder for the diagnosis, notes and PR text" }
  },
  "dirs": [{ "path": "../logs", "read_only": true }],
  "max_cost": 5.00
}
```

The three links are ordinary flows that you can also run on their own:

| Link | Its flow says | What auto checks |
|---|---|---|
| `diagnose` | Read the code and the logs in `../logs`, find the cause of `{{issue}}`, and write the cause and a fix plan to `{{out}}/diagnosis.md`. Don't change code. | `"outputs": ["{{out}}/diagnosis.md"]` must exist and not be empty. Then the gate: `{{out}}/APPROVED` must exist. |
| `implement_fix` | Make the fix described in `{{path}}` (the approved diagnosis), add a regression test, run `python -m pytest -q`, and summarize the change in `{{out}}/changes.md`. | `"check": "python -m pytest -q"`: the whole suite must pass (`"allow_commands": ["python -m pytest *"]` lets the agent run it too). `"outputs": ["{{out}}/changes.md"]`. |
| `write_pr` | Turn `{{path}}` (the change summary) into a pull request title and description in `{{out}}/PR.md`. | `"outputs": ["{{out}}/PR.md"]`. |

Each link works on what the previous one produced: `implement_fix` gets the diagnosis, and `write_pr` gets the change summary. Every link can read `../logs`, and none can change it: the folder is read-only (Claude Code blocks file edits there, and Codex's sandbox keeps it read-only).

```bash
auto fix_issue --var issue='Refunds over $1,000 are rounded to the nearest dollar' --var out=fixes/issue-812
```

The chain stops at the gate, on purpose:

```text
✗ chain fix_issue broken at link 1/3 (diagnose) · 94.2s · $0.41
  handover check `test -f /home/you/shop/fixes/issue-812/APPROVED` failed
  not run: implement_fix, write_pr

  fix it, then continue from link 1:
    auto resume 20261203-101544-4521007-c9e2
  or, if you fixed the files by hand, check them without re-running the agent:
    auto resume 20261203-101544-4521007-c9e2 --recheck
```

Read `fixes/issue-812/diagnosis.md`. If you agree, approve it and let the chain continue:

```bash
touch fixes/issue-812/APPROVED && auto resume 20261203-101544-4521007-c9e2 --recheck
```

`--recheck` re-runs the gate without paying for the diagnosis again, then runs the fix and the write-up. If you don't agree, edit the diagnosis (or the `diagnose` prompt) and resume. If the fix later fails its tests and runs out of retries, the chain stops at that link and `auto resume` picks up there. The diagnosis you approved is kept.

Why this saves hours: nobody writes code against a wrong diagnosis, the test suite gates every fix, the routine write-up runs on a cheap model, and the whole thing is one command you can run again for the next bug. See [Chains](chains.md) for more patterns: validators, schema checks, scorers and blind grading.

## 4. Triage new tickets all day, with no agent waiting

**The job:** support tickets land in `inbox/` as files through the day. Each one needs a label (`kind/area`) in `triage/` soon after it arrives. An agent can watch the folder itself, but then it waits, looks again and re-reads its whole conversation on every look. A **timer** keeps that loop outside any agent.

The flow does one pass: label whatever is waiting.

```json
{
  "description": "Label every ticket in inbox/ that has no file in triage/",
  "prompts": ["triage_new"],
  "tools": ["read", "edit"],
  "check": "sh tools/labels_ok.sh"
}
```

A small script, `tools/pending.sh`, exits 0 when a ticket is waiting. The timer uses it so that no agent starts when there is nothing to do:

```bash
auto triage_new --every 15m --times 32 --for 8h --max-cost 3 \
  --if 'sh tools/pending.sh' --until 'test -f inbox/CLOSED' --dry-run
```

```text
◆ a timer for `triage_new` in /home/you/support
  runs:       up to 32, 15m apart (first now); ends within 8h
  each tick:  runs the flow only when `sh tools/pending.sh` passes (checked every 15m)
  stops early: when `test -f inbox/CLOSED` passes · after 2 failed runs in a row · at $3 spent
  worst case: 32 runs, about $3 in total (checked before each agent step)
  agent:      triage_new → claude · autonomy edits · tools: read, edit
! its runs may edit files in /home/you/support while you work there too; run it on a git worktree, or use a flow that only reads
dry run: no timer was started
```

Run it again without `--dry-run` and confirm. Then go do something else:

```bash
auto timer status triage_new   # runs done, passed, failed and left; time and money left; the next run
auto timer pause <id>          # hold it over lunch; auto timer resume <id> goes on
auto timer stop <id>           # done early
```

Each tick with work is an ordinary run with its check, recorded and resumable. A tick with nothing waiting costs a shell command, not an agent. The timer ends after 32 runs, after 8 hours, at $3, after two failed runs in a row, or once `inbox/CLOSED` exists, whichever comes first. If the flow or its prompt changes meanwhile, it ends rather than run something you didn't approve. See [Timers](timers.md).
