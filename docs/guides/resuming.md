# Resuming a failed run

A long run that fails near the end shouldn't cost you the whole run again. `auto resume` continues a failed or interrupted run: the work that succeeded is kept, and only what failed runs again. The agent is told why it failed, plus anything you'd like to add.

```bash
auto unittest_to_pytest --each -j 4           # 59 of 60 ok
auto resume                                   # runs the 1 that failed, told why
```

It works on flow runs (this page) and on chains ([Resuming a broken chain](chains.md#resuming-a-broken-chain)).

## When a run fails

A failed run ends by saying how to continue:

```text
  ✓ test_billing.py   claude · 41.3s
  ✗ test_legacy_io.py  check `python -m pytest -q /home/you/shop/tests/test_legacy_io.py` failed: 1 failed, 11 passed in 0.42s
  ✓ test_invoices.py  claude · 52.0s

✗ unittest_to_pytest 2 of 3 ok · 98.4s · 61k / 3200 tokens · $0.4100

  fix it, then continue (the 2 that worked are kept):
    auto resume 20261203-141502-3301122-8a1f
  add --note "…" to tell the agent what to do differently
  or, if you fixed the files by hand, check them without running the agent:
    auto resume 20261203-141502-3301122-8a1f --recheck
```

`--json` and `--report` carry the same thing as `id` and `resume`, so an agent or a CI job can act on it. `auto runs --status error` lists the failed runs with their ids, and `auto resume <id> --dry-run --json` says what a resume would keep and run again (`kind: "resume_dry_run"`).

In `auto ui`, the **Runs** tab lists every run with why it failed (a failed check's first failing line, and its saved output: `e` opens it); `enter` on a failed run offers the ways below as buttons: resume, with a note, recheck, or continue the conversations.

## The ways to continue

| Command | What it does |
|---|---|
| `auto resume [ID]` | Runs the failed units again, each told why it failed (the same feedback a retry gets: the check's output, the missing output, the agent's own reason). Units that succeeded are kept. Without an id: the newest unfinished run started in this folder (or a folder inside it); a run from another folder is resumed only by its id. |
| `auto resume ID --note "…"` | The same, plus your correction: *"the fixture lives in tests/data"*, *"don't touch the public API"*. It's added to the run's own note, and every attempt sees it, retries included. |
| `auto resume ID --recheck` | You fixed the files yourself. auto checks them again (the flow's `check`, its `outputs`, `must_edit`) without running an agent, and marks the units that pass as done. |
| `auto resume ID --continue` | Each failed unit goes back into its own agent conversation, so the agent keeps everything it already read. The conversation already holds the task, so it is sent only what went wrong (and your note), not the whole prompt again. Claude Code continues in a copy of the conversation (the original stays as it was); Gemini, Copilot and Codex continue the conversation itself. A unit with no recorded conversation, one that last ran with another agent, or one whose agent timed out or exited with an error (its conversation may not have been saved), starts fresh, with the failure as context. A conversation the cost cap (`--max-cost`) or a note stopped was saved, so it is reopened. |
| `auto resume ID --dry-run` | Shows what is kept, what runs again and why, the text the first unit would be given, and its agent command. Nothing runs. |

Options such as `--brand`, `--model`, `--var`, `--retries`, `--fallback`, `--jobs` or `--max-cost` override the original run's; everything else is as it was: the same folder, auto home, targets, folders (read-only ones stay read-only) and tags. The flow is used as it is *now*, so a prompt you fixed after the failure is the one that runs. `--max-cost` covers what the resume spends.

## What runs again, and what it's told

| The unit in the earlier run | On resume |
|---|---|
| Succeeded | Kept as it was: not run, not paid for again, shown as *kept*. |
| Failed | Runs again. Its first attempt is told: *"This continues auto run …, where this work failed"*, and why. |
| Was running when the run was interrupted (Ctrl+C, a closed terminal, a crash) | Runs again, told the files may contain partial changes from the interrupted attempt. |
| Was stopped by the cost cap | Runs again, told it was stopped partway (not that it "failed"). A unit the cap stopped before its agent started runs as it would have. |
| Never started | Runs as it would have. |

Notes added to the earlier run with `auto note` (and to the runs it resumed) still apply to the work: each unit that runs again gets the ones meant for it (all units, its file, or that unit) under *"Notes from the person running auto"*, whether or not they reached an agent before.

Files are **not** restored: the agent continues from what the failed attempt left, which is usually what you want for a small fix. (A chain is different: it restores what the broken link received; see [Chains](chains.md#resuming-a-broken-chain).)

## `--recheck`: judged honestly

A recheck runs no agent, so it judges only what it can:

- the flow's `check` (or `--check`) always runs;
- declared `outputs` must exist, and if a missing output was the failure, must have been written since;
- `must_edit` is judged only if an unchanged target was the failure: a target must have changed since the failed attempt started;
- a unit the agent itself failed (a timeout, an exit code, `AUTO_FAILED`) has nothing to recheck unless the flow has a check, and says so rather than passing;
- a unit no agent ever worked on (the run never got to it, it was interrupted while it ran, or every attempt failed before its first step, such as an agent that isn't installed) never passes a recheck: its files are as they were, so it fails with "nothing to recheck" and runs on a resume without `--recheck`.

Changes are judged by file modification times, so a `git checkout` or `touch` counts as a change. Rechecked units show as *rechecked* in reports and on the dashboard, and don't count as an agent's work.

## Rules

- `auto resume` without an id looks only at runs started in this folder or a folder inside it. A run from another folder is resumed only by its id: resuming it runs an agent in that other project.
- A run that failed before any agent started (a pattern that matched no files, a missing agent) has nothing to keep. A bare `auto resume` passes over it to the newest run that did work, and `auto resume ID` says to fix the cause and run the flow again.
- A [timer](timers.md)'s runs are left out of a bare `auto resume`, since the timer decides what runs next. Resume one by its id (`auto timer show <id>` lists them).
- A run is resumed once. The resume is a new run, linked to the old one; resume the newest one, or pass `--again`.
- A run whose process is still alive (for example suspended with Ctrl+Z) is never resumed under it. A run stopped with Ctrl+C can be resumed straight away. (A process that started after the run did is another program that was given the same process id, and doesn't count.)
- `--path`, `--each` and `--then` can't be changed: run the flow again for a different set of files.
- Runs of an [agent handover](agent-handover.md) continue with `auto takeover`; a chain's link is resumed through its chain.
- Resuming needs the run history. On throwaway CI runners keep `AUTO_HISTORY_DIR` between jobs, or run the flow again. The history keeps the newest 500 runs. A failed or interrupted run that hasn't been resumed is also kept for 14 days, even when newer runs (a busy timer, say) push past 500, up to 1,000 records in all.
