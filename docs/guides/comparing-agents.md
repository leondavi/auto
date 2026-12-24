# Comparing agents

Which agent is best at *your* job? Run the same flow on several of them, side by side:

```bash
auto compare polish_docs --brands claude,codex,gemini --path docs/guide.md --judge claude
```

```
◆ polish_docs — side by side

  Agent   Result  Time   Tokens in/out  Cost     Changes            Check  Score
  claude  ok      41.2s  58.1k / 2210   $0.0712  1 files +18 −22    —      8.5/10 ★
  codex   ok      33.9s  41.0k / 1904   —        1 files +11 −14    —      7.0/10
  gemini  ok      29.4s  39.7k / 1650   —        1 files +25 −19    —      6.5/10
```

- **Each agent works on its own copy** of the files, kept under `auto-compare/<flow>-<time>/<agent>/` so you can open and diff them. Your originals are never touched.
- **Changes** counts files and lines added/removed per agent.
- **Each agent uses its own model.** The flow's `model` goes only to the flow's own agent; the others use their `brands.<id>.model`, or their default.
- **`--check "npm test"`** runs the command in each copy — pass/fail per agent.
- **`--judge <agent>`** asks an agent to score every result 1–10. Results are shown to the judge as anonymous "Candidate A, B, C" so it can't favour itself.
- **`--max-cost 2`** caps the whole comparison, every agent and the judge together (default: the flow's `max_cost`). It counts what the agents report, so it can only count agents that report their cost (Claude Code); auto says which ones don't. If the cap is reached before judging, the results are not judged.
- **`--dry-run`** prints each agent's prompt and command and runs nothing (`--json`: `kind: "compare_dry_run"` with one `plans[]` entry per agent, each like a flow's `--dry-run --json`).
- **★** marks the best result: succeeded, passed its check, highest score, then cheapest, then fastest.

Add `--json`, `--report file.json` or `--markdown summary.md` for machine-readable output, exactly like flow runs.
