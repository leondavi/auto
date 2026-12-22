#!/bin/bash
# Summarise results/runs/*/meta.json per arm: bash summarize.sh [results-dir]
r=${1:-$(cd "$(dirname "$0")" && pwd)/results}
cat "$r"/runs/*/meta.json | jq -s -r '
  def mean(f): (map(f | numbers) | if length > 0 then (add / length) else null end);
  def r2: if . == null then "–" else (. * 100 | round / 100 | tostring) end;
  def r4: if . == null then "–" else (. * 10000 | round / 10000 | tostring) end;
  def r0: if . == null then "–" else (. | round | tostring) end;
  group_by([.task, .arm]) | map({task: .[0].task, arm: .[0].arm, n: length,
    correct: mean(.correct), missed: mean(.missed), lat: mean(.latency_mean_s), latmax: mean(.latency_max_s),
    cost: mean(.cost), main_cost: mean(.main_cost), worker_cost: mean(.worker_cost),
    turns: mean(.main_turns), ctx: mean(.main_ctx_peak), ctxsum: mean(.main_ctx_sum),
    workers: mean(.worker_runs), idle: mean(.idle_worker_runs), subagents: mean(.subagents),
    early: (map(select(.main_ended_before_close)) | length), stray: (map(.stray_timers) | add),
    checks: mean(.main_checks), gap: mean(.main_max_gap_s)})
  | (["task", "arm", "n", "correct /6", "missed", "latency s (mean / max)", "cost $ (main + workers)", "main turns", "main ctx peak", "main ctx total", "worker runs (idle)", "subagents", "main quit early", "stray timers", "main checks (longest gap s)"] | join(" | ") | "| " + . + " |"),
    ("|" + ([range(15)] | map("---") | join("|")) + "|"),
    (.[] | [.task, .arm, (.n | tostring), (.correct | r2), (.missed | r2), "\(.lat | r0) / \(.latmax | r0)",
            "\(.cost | r4) (\(.main_cost | r4) + \(.worker_cost | r4))", (.turns | r0), (.ctx | r0), (.ctxsum | r0),
            "\(.workers | r2) (\(.idle | r2))", (.subagents | r2), (.early | tostring), (.stray | tostring),
            (if (.checks // 0) > 0 then "\(.checks | r0) (\(.gap | r0))" else "–" end)] | join(" | ") | "| " + . + " |")'
