# Reports

`--json`, `--report FILE` and the GitHub Action produce the same JSON (`--json` prints it indented at a terminal and on one line when its output goes to a pipe or a file, so an agent or a script reads less; the keys are the same):

```json
{
  "kind": "flow",
  "flow": "polish_docs",
  "id": "20261216-101500-1230000-4f2a",
  "status": "done",
  "ok": true,
  "duration_ms": 41210,
  "totals": { "units": 2, "ok": 2, "failed": 0, "refused": 1, "refused_units": 1,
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
- **usage** appears when the agent CLI reports it: Claude Code reports tokens and cost; Gemini CLI and Codex report tokens; Copilot CLI reports neither. Gemini's thinking tokens count as output and its tool-use prompt as input, as other agents count them. Fields that are unknown are omitted, never guessed. `input_tokens` counts every prompt token; `cache_read_tokens` and `cache_write_tokens` say how many of them the provider's prompt cache served and wrote (Claude Code reports both, Codex and Gemini CLI the reads). Cache writes cost more than plain input and reads a small fraction of it, so a run's cost depends more on them than on the total. A step that continued a conversation (a retry, a step continued after a note or after stopping at the cost cap, `auto resume --continue`) is charged only what it added: Claude Code reports a continued conversation's cost including the one it continued, which auto had counted already, so that total is kept as the step's `session_cost_usd`. Claude Code's tokens count every agent in the conversation, the subagents it started included (its `modelUsage`); for a continued conversation they too include the one it continued, so a step's `usage` tokens are what it added and the conversation's totals are kept as its `session_tokens`. When auto didn't count the conversation it continued (one a person had, say, in `auto handover --source`), the step's tokens are its main agent's alone (its subagents' are left out), so earlier work is never counted as this step's. The `output` is the whole reply: when work in the background started another turn, the earlier turns' text comes first.
- **totals.cost_partial** is `true` when the run's cost leaves out steps whose agent reported no cost (a Claude Code unit and a Copilot fallback, say): the run cost more than it says. The summary line says which agents, as `(partial: copilot reports no cost)`. Absent otherwise. Chain reports have it too.
- **model** on a step is the model it asked for (the flow's, `--model` or the agent's settings); absent when the agent CLI used its own default.
- **output** is the agent's final message. When a step fails, **error** says why: the agent's own `AUTO_FAILED:` reason, "timed out", the exit code with the end of stderr, or the signal that ended the agent (e.g. `terminated by signal 9 (SIGKILL: …)`). A check stopped by `--timeout` ends its output with "timed out after Ns".
- **reason** appears on a failed unit: one short line saying why it failed (the last attempt's error, a failing check's last line, or the failed step's error), so you don't have to dig through the attempts.
- **kind**, **id** and **status** are the same in flow and chain reports: `kind` is `flow` or `chain`, `id` is the run's id in the run history (when history is on), and `status` is `done` or `error`, as in the run's history record. A failed run also has a top-level **reason**, one line saying why. So a script can read `.id`, `.status`, `.ok`, `.reason`, `.totals` and `.resume` without asking which kind of run it was.
- **totals.refused** counts the tool calls the agents were refused for want of an approval (a command not in `allow_commands`, say), each unit's repeats once, and **totals.refused_units** the units that had any. Both are left out when zero. Each step lists its own as **denied**. Only Claude Code reports refused calls. The terminal summary and the dashboard show the count too.
- **run_id** is an older name of `id`, kept so existing scripts keep working (a chain report has `chain_id` instead). Read **`id`**: it is the canonical key in every report and in `auto runs --json`. On a failed run, **resume** is the command that continues it, keeping the units that worked (`auto resume <id>`; see [Resuming a failed run](../guides/resuming.md)).
- **live_notes** lists the notes added while the run ran (`auto note`; see [Live notes](../guides/live-notes.md)): `{id, level, text, file?, added_at, units?, from_agent?, deliveries: [{link?, unit, at, how}], status}`. `level` is `soft`, `now` or `hard`; `status` is `delivered` or `not delivered` (it never reached an agent). Absent when there were none. Chain reports have it too.
- A step a hard note stopped has `"stopped_for_note": true` and no `error`: the step went on with the note (the next step in the list), and it isn't a failed attempt.
- A step Claude Code stopped at the run's cost cap has `"stopped_for_cost": true`. While the run has money left (or the cap was raised), the next step in the list continues the same conversation and the attempt goes on, up to three times in one step; if not, if the conversation can't be continued, or if it stops a fourth time, the run stops and the attempt fails with "cost limit reached".
- An attempt that changed a read-only folder its agent's CLI can't keep read-only has **read_only_changed**: the changed files (at most 200), and an error starting `read-only folder changed:`. It is not retried and no fallback agent runs (see [Read-only folders](flow-format.md)). Absent otherwise.
- A failed **check** whose output was longer than the 2,000 characters kept has **size** (`{bytes, lines}`), **first_failure** (`line N: …`, the first line reporting a failure before the end kept, when there is one), **failure_context** (up to 10 lines after it, at most 800 characters) and **log** (where its whole output is saved, `.auto-logs/` in the work folder). A retry is told all of them.
- **warnings** lists what auto warned about before the run, as `--dry-run` does: a placeholder nothing fills, a folder that isn't shared, a target outside the work folder, something the agent's CLI can't do of what the run asks. They are printed on stderr once for the whole run too. Absent when there were none.
- A report made by `auto resume` has **resumed_from** (the run it continued), and with `--continue`, **warnings** for the units that started in a new conversation instead (and why). Units kept from that run have `"reused": true` and don't count toward `totals.usage`; an attempt that only checked files fixed by hand (`--recheck`) has `"rechecked": true` and no steps.

`auto compare --json` returns `{ flow, dir, judge, best, entries: [{ brand, ok, duration_ms, usage, files_changed, lines_added, lines_removed, check_ok, score, reason, error, output, dir }] }`.

## Chain reports

A chain's `--json` / `--report` has the same `kind`, `id`, `status`, `ok`, `reason`, `resume` and `totals` (`units` = links; `refused` and `refused_units` across the links that ran) as a flow report, plus:

```text
kind            "chain"
chain           the chain's name (or "a → b" for --then)
id              its run id (resume it with `auto resume <id>`); `chain_id` is an older name of it
status          done · error
broken_at       the link that broke (1-based), when it broke
reason          why
resume          the exact command to continue
resumed_from    the run it resumed, if any
live_notes      notes added while it ran (as in a flow report)
links[]         per link: flow, status (ok · failed · broken · skipped · reused),
                inputs, handover (files passed on), problems, check, check_ok,
                changed, duration_ms, usage, run_id, kat, findings,
                session ("continue" when the chain asks for it), continued
                (true when its agent did continue the previous link's
                conversation), and `report` (its flow report, with the
                link's run id as `id`)
```

### Findings (KAT)

A link set to hand on findings ([Findings (KAT)](../guides/chains.md#findings-kat)) has two more fields, in the chain report and in the chain's run record alike:

- **kat** is the link's own `"kat"` option, as written in the chain: `true` or `{"max_bytes": N}`. It is kept so `auto resume` still asks that link for findings. Absent when the link doesn't set it (a flow's own `"kat"` still applies, but isn't copied here).
- **findings** says what the gate did with the link's findings. It appears once the link has run: for a link whose findings passed, and for a link that failed because its findings were refused on every attempt (with the agent's last block kept in `raw`):

```json
"findings": {
  "verdict": "trimmed",
  "file": "<history>/20261204-151203-1170003-4f2a.handover/0/kat.json",
  "raw": "<history>/20261204-151203-1170003-4f2a.handover/0/kat.raw.txt",
  "bytes": 11904,
  "max_bytes": 12288,
  "claims": 4,
  "hypotheses": 2,
  "notes": ["demoted to a hypothesis: \"the cache is never cleared on restart\" (no evidence)",
            "not included (over the 12.0 KB budget): open questions"]
}
```

```text
verdict      accepted · trimmed (parts left out to fit the budget) · refused ·
             none (re-checked by hand with --recheck: no agent ran, so no findings)
file         the checked findings that travel to the next link (absent unless
             accepted or trimmed); `auto kat show <file>` prints it
raw          what the agent wrote in its ```kat block, as written, kept even when
             refused (absent when there was no block); `auto kat check <raw>` re-tests it
bytes        their size at the gate, with room kept for the freshness labels
             added on delivery
max_bytes    the budget it had to fit (12288 unless the link or flow sets another)
claims       claims that kept their checked evidence
claims_dropped  claims the budget cut (absent when none); the terminal warns
             too, and the whole packet beside `file` still has them
hypotheses   hypotheses, including claims auto demoted
notes        in plain words: each demotion, each part left out, or why it was refused
```

Refused findings break the chain at that link, so the link's `problems` and the report's `reason` say why too. The findings are saved in the run history next to the link's handover snapshot (`<chain id>.handover/<link>/`, links counted from 0; `<history>` is the run history folder, or `AUTO_HISTORY_DIR`), and is cleaned up with its run.

