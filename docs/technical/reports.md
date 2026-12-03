# Reports

`--json`, `--report FILE` and the GitHub Action produce the same JSON:

```json
{
  "flow": "polish_docs",
  "ok": true,
  "duration_ms": 41210,
  "totals": { "units": 2, "ok": 2, "failed": 0,
              "usage": { "input_tokens": 120400, "output_tokens": 4100, "cost_usd": 0.142 } },
  "units": [
    {
      "targets": ["/repo/docs/guide.md"],
      "ok": true,
      "brand": "claude",
      "duration_ms": 20480,
      "usage": { "input_tokens": 60200, "output_tokens": 2050, "cost_usd": 0.071 },
      "attempts": [
        {
          "brand": "claude", "attempt": 1, "ok": true, "duration_ms": 20480,
          "steps": [
            { "label": "proofread", "ok": true, "exit_code": 0, "duration_ms": 9800,
              "usage": { "input_tokens": 30100, "output_tokens": 990, "cost_usd": 0.034 },
              "output": "Fixed 6 typos …" }
          ],
          "check": { "command": "npx markdownlint-cli2 docs/guide.md", "ok": true, "exit_code": 0, "output": "" }
        }
      ]
    }
  ]
}
```

- A **unit** is one run of the flow: over all targets, or one target with `--each`.
- **attempts** lists every try in order — retries of the same agent, then fallback agents. A missing agent shows up as an attempt with `"error": "'codex' is not installed"`.
- **steps** are the prompts of a `sequential` flow (one step for `combined`).
- **usage** appears when the agent CLI reports it: Claude Code reports tokens and cost; Gemini CLI and Codex report tokens; Copilot CLI reports neither. Fields that are unknown are omitted, never guessed.
- **output** is the agent's final message. When a step fails, **error** says why: the agent's own `AUTO_FAILED:` reason, "timed out", the exit code with the end of stderr, or the signal that ended the agent (e.g. `terminated by signal 9 (SIGKILL: …)`). A check stopped by `--timeout` ends its output with "timed out after Ns".
- **reason** appears on a failed unit: one short line saying why it failed (the last attempt's error, a failing check's last line, or the failed step's error), so you don't have to dig through the attempts.
- **run_id** is the run's id in the run history (when history is on). On a failed run, **resume** is the command that continues it, keeping the units that worked (`auto resume <id>`; see [Resuming a failed run](../guides/resuming.md)).
- **live_notes** lists the notes added while the run ran (`auto note`; see [Live notes](../guides/live-notes.md)): `{id, level, text, file?, added_at, units?, from_agent?, deliveries: [{link?, unit, at, how}], status}`. `level` is `soft`, `now` or `hard`; `status` is `delivered` or `not delivered` (it never reached an agent). Absent when there were none. Chain reports have it too.
- A step a hard note stopped has `"stopped_for_note": true` and no `error`: the step went on with the note (the next step in the list), and it isn't a failed attempt.
- A report made by `auto resume` has **resumed_from** (the run it continued). Units kept from that run have `"reused": true` and don't count toward `totals.usage`; an attempt that only checked files fixed by hand (`--recheck`) has `"rechecked": true` and no steps.

`auto compare --json` returns `{ flow, dir, judge, best, entries: [{ brand, ok, duration_ms, usage, files_changed, lines_added, lines_removed, check_ok, score, reason, error, output, dir }] }`.

## Chain reports

A chain's `--json` / `--report` has the same `ok` and `totals` (`units` = links) as a flow report, plus:

```text
kind            "chain"
chain           the chain's name (or "a → b" for --then)
chain_id        its run id (resume it with `auto resume <id>`)
broken_at       the link that broke (1-based), when it broke
reason          why
resume          the exact command to continue
resumed_from    the run it resumed, if any
live_notes      notes added while it ran (as in a flow report)
links[]         per link: flow, status (ok · failed · broken · skipped · reused),
                inputs, handover (files passed on), problems, check, check_ok,
                changed, duration_ms, usage, run_id, and `report` (its flow report)
```

