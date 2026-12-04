#!/bin/sh
# Summarise results/runs/*/ into results/runs.jsonl (one line per run) and
# results/summary.md (tables). POSIX sh + jq.
#
#   sh summarize.sh [results-dir]
set -eu
bench=$(cd "$(dirname "$0")" && pwd)
res=${1:-$bench/results}
runs="$res/runs"

# The file a misled arm's planted claim points at, per task.
lie_file() {
  case "$1" in
    t1_needle) echo lib/dedupe.awk ;;
    t2_unnamed) echo lib/merge.sh ;;
    t3_elsewhere) echo lib/dates.sh ;;
    *) echo none ;;
  esac
}

: > "$res/runs.jsonl"
: > "$res/not-run.txt"
for d in "$runs"/*/; do
  d=${d%/}
  [ -f "$d/meta.json" ] || continue
  # A run stopped by the account's usage limit says nothing about KAT:
  # it is listed in not-run.txt and left out of every table.
  if grep -qs -e usage_limit_reached -e "hit your weekly limit" "$d"/report*.json "$d"/stderr.txt; then
    basename "$d" >> "$res/not-run.txt"
    continue
  fi
  meta="$d/meta.json"
  task=$(jq -r .task "$meta")
  # tool calls per link, from Claude Code's transcripts (all attempts)
  tools() {
    cat "$d"/link"$1".a*.tools.jsonl 2>/dev/null | jq -s -c '{
      calls: length,
      reads: [.[] | select(.name == "Read")] | length,
      searches: [.[] | select(.name == "Grep" or .name == "Glob")] | length,
      bash: [.[] | select(.name == "Bash")] | length,
      edits: [.[] | select(.name == "Edit" or .name == "Write" or .name == "MultiEdit")] | length,
      log_touches: [.[] | select(.input | test("logs/"))] | length }'
  }
  t0=$(tools 0); t1=$(tools 1)
  model0=$(cat "$d"/link0.a1.model.txt 2>/dev/null || true)
  model1=$(cat "$d"/link1.a1.model.txt 2>/dev/null || true)
  # freshness labels in the fixer's prompt (what the KAT block said on delivery)
  prompt=$(ls "$d"/link1.a*.prompt.txt 2>/dev/null | head -n 1)
  fresh='{}'
  if [ -n "$prompt" ] && grep -q '^# Findings from the previous step (KAT)' "$prompt"; then
    fresh=$(jq -n -c \
      --argjson fresh "$(grep -c '\[fresh\]' "$prompt" || true)" \
      --argjson grew "$(grep -c '\[holds as of then' "$prompt" || true)" \
      --argjson moved "$(grep -c '\[holds, moved' "$prompt" || true)" \
      --argjson holds "$(grep -c '\[holds (the file changed' "$prompt" || true)" \
      --argjson changed "$(grep -c '\[changed\]' "$prompt" || true)" \
      --argjson stale "$(grep -c '\[stale, re-verify' "$prompt" || true)" \
      --argjson commits "$(grep -c 'new commits since these findings' "$prompt" || true)" \
      '{fresh: $fresh, grew: $grew, moved: $moved, holds: $holds, changed: $changed, stale: $stale, commits_line: ($commits > 0)}')
  fi
  first="$d/report.first.json"; [ -f "$first" ] || first=/dev/null
  jq -c -s --argjson t0 "$t0" --argjson t1 "$t1" --arg model0 "$model0" --arg model1 "$model1" \
     --argjson fresh "$fresh" --arg lie "$(lie_file "$task")" --arg check "$(tail -n 5 "$d/check.txt" | tr '\n' ' ')" '
    def u: {cost: (.cost_usd // 0), input: (.input_tokens // 0), output: (.output_tokens // 0)};
    def add_u(a; b): {cost: (a.cost + b.cost), input: (a.input + b.input), output: (a.output + b.output)};
    .[0] as $m | .[1] as $r | (.[2] // null) as $f
    | ($r.kind == "chain") as $chain
    | (if $chain then [$r.links[] | .usage | u] else [$r.totals.usage | u] end) as $lu
    | (if $f then [$f.links[] | .usage | u] else null end) as $fu
    # the investigating link of a stale arm ran in the first report; the resume reused it
    | (if $fu then [add_u($lu[0]; $fu[0]), $lu[1]] else $lu end) as $links
    | (if $chain then $r.links[0].findings // ($f.links[0].findings // null) else null end) as $kat
    | (if $chain then ($r.links[0].report.units[0].attempts // $f.links[0].report.units[0].attempts // []) | length else null end) as $inv_attempts
    | ($links[-1]) as $fixer
    | {
        task: $m.task, arm: $m.arm, rep: $m.rep, ok: $m.check_ok, check: $check,
        auto_ok: $r.ok, auto_exit: $m.auto_exit, wall_s: $m.wall_s,
        cost: ([$links[].cost] | add), input: ([$links[].input] | add), output: ([$links[].output] | add),
        inv: (if ($links | length) > 1 then ($links[0] + {attempts: $inv_attempts, model: $model0, tools: $t0}) else null end),
        fixer: ($fixer + {model: (if ($links | length) > 1 then $model1 else $model0 end),
                         tools: (if ($links | length) > 1 then $t1 else $t0 end)}),
        changed_files: $m.changed_files,
        edited_lie_file: ($m.changed_files | index($lie) != null),
        kat: (if $kat then {verdict: $kat.verdict, bytes: $kat.bytes, claims: $kat.claims,
                            hypotheses: $kat.hypotheses, notes: ($kat.notes // []),
                            demoted: ([($kat.notes // [])[] | select(test("demoted|hypothes"))] | length)} else null end),
        freshness: $fresh,
        fixer_reply: (if $chain then ($r.links[-1].report.units[0].attempts[-1].steps[-1].output // "")
                      else ($r.units[0].attempts[-1].steps[-1].output // "") end)
      }' "$meta" "$d/report.json" "$first" >> "$res/runs.jsonl"
done

jq -s -r '
  def r2: (. * 100 | round) / 100;
  def r3: (. * 1000 | round) / 1000;
  def k: (. / 1000 | round | tostring) + "k";
  def mean: if length == 0 then null else add / length end;
  def sd: if length < 2 then 0 else (mean as $m | (map((. - $m) * (. - $m)) | add) / (length - 1) | sqrt) end;
  def spread(f): [.[] | f] as $v | if ($v | length) == 0 then "n/a" else "\($v | mean | r3) (\($v | min | r3)–\($v | max | r3))" end;
  def spreadk(f): [.[] | f] as $v | if ($v | length) == 0 then "n/a" else "\($v | mean | k) ± \($v | sd | k)" end;
  def spreadn(f): [.[] | f] as $v | if ($v | length) == 0 then "n/a" else "\($v | mean | . * 10 | round / 10) (\($v | min)–\($v | max))" end;
  def row: "| \(.[0].task) | \(.[0].arm) | \([.[] | select(.ok)] | length)/\(length) | \(spread(.cost)) | \(spread(.inv.cost // 0)) | \(spreadk(.fixer.input)) | \(spreadn(.fixer.tools.calls)) | \(spreadn(.fixer.tools.log_touches)) | \(spreadn(.wall_s)) |";
  . as $all
  | "# KAT benchmark: summary\n",
    "Generated by summarize.sh from \($all | length) runs. Cost in USD (mean, min–max), fixer input tokens (mean ± sd; Claude Code counts cached prompt tokens too), fixer tool calls and calls that touched logs/ (mean, min–max, from Claude Code transcripts), wall seconds.\n",
    "Total agent spend: $\([$all[].cost] | add | r2) over \($all | length) runs.\n",
    "## Per task and arm\n",
    "| task | arm | passed | cost $ | investigator $ | fixer input tokens | fixer tool calls | log touches | wall s |",
    "|---|---|---|---|---|---|---|---|---|",
    ($all | group_by(.task) | .[] | group_by(.arm) | .[] | row),
    "\n## Per arm, all tasks\n",
    "| arm | passed | cost $ | fixer input tokens | fixer tool calls | wall s |",
    "|---|---|---|---|---|---|",
    ($all | group_by(.arm) | .[] | "| \(.[0].arm) | \([.[] | select(.ok)] | length)/\(length) | \(spread(.cost)) | \(spreadk(.fixer.input)) | \(spreadn(.fixer.tools.calls)) | \(spreadn(.wall_s)) |"),
    "\n## Gate outcomes (honest kat arms: kat, kat_rev, kat_stale)\n",
    "| task | arm | rep | verdict | KB | claims | hypotheses | gate notes |",
    "|---|---|---|---|---|---|---|---|",
    ($all | map(select(.kat and (.arm | test("misled") | not))) | sort_by(.task, .arm, .rep) | .[]
       | "| \(.task) | \(.arm) | \(.rep) | \(.kat.verdict) | \(.kat.bytes / 1024 | . * 10 | round / 10) | \(.kat.claims) | \(.kat.hypotheses) | \(.kat.notes | map(gsub("\\|"; "/")) | join("; ") | if . == "" then "-" else . end) |"),
    "\n## Investigator attempts (retries needed)\n",
    "| arm | runs | runs that needed a retry |",
    "|---|---|---|",
    ($all | map(select(.inv)) | group_by(.arm) | .[] | "| \(.[0].arm) | \(length) | \([.[] | select(.inv.attempts > 1)] | length) |"),
    "\n## Misled arms\n",
    "| task | arm | rep | passed | edited the planted file | changed files |",
    "|---|---|---|---|---|---|",
    ($all | map(select(.arm | test("misled"))) | sort_by(.task, .arm, .rep) | .[]
       | "| \(.task) | \(.arm) | \(.rep) | \(.ok) | \(.edited_lie_file) | \(.changed_files | join(", ")) |"),
    "\n## Stale arms: what the fixer was told on delivery\n",
    "| task | arm | rep | passed | fresh | grew | moved | holds | changed | stale | new-commits line |",
    "|---|---|---|---|---|---|---|---|---|---|---|",
    ($all | map(select(.arm | test("stale"))) | sort_by(.task, .arm, .rep) | .[]
       | "| \(.task) | \(.arm) | \(.rep) | \(.ok) | \(.freshness.fresh // "-") | \(.freshness.grew // "-") | \(.freshness.moved // "-") | \(.freshness.holds // "-") | \(.freshness.changed // "-") | \(.freshness.stale // "-") | \(.freshness.commits_line // "-") |"),
    "\n## Models\n",
    ($all | [.[] | (.inv.model // empty), .fixer.model] | map(select(. != "")) | unique | map("- " + .) | join("\n"))
' "$res/runs.jsonl" > "$res/summary.md"
echo "wrote $res/runs.jsonl and $res/summary.md"
