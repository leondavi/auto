#!/bin/sh
# Work benchmark harness (POSIX sh + jq).
#
#   sh run.sh [plan.txt] [jobs]        # every line of the plan, 4 at a time
#   sh run.sh one <task> <arm> <rep>   # one run
#
# Part 1 arms: single, subagent, auto_check, auto. Part 2 (the main agent's
# context) arms: inline, subagent, auto. Every agent is set in
# auto.config.json; every arm of a task gets the same repository, task text,
# allowed commands, tools and timeout. Only how the work is organised differs.
#
# A run copies the task's repository into a fresh git repository outside this
# checkout, runs the arm with auto (--json), runs the hidden check (which
# prints "score K/N"), and keeps what it left in results/runs/<task>.<arm>.<rep>/:
# auto's report, the diff, the check's output, any KAT packet, the
# transcripts, and agents.jsonl, one line per agent measured by measure.sh.
# Then: python3 analyze.py
#
# Environment: AUTO (the auto binary; default: the one on PATH), WORK_BENCH_WORK
# (scratch folder), WORK_BENCH_CAP (--max-cost per run in USD, default 5),
# WORK_BENCH_RESULTS (results folder, default results/).
set -u
bench=$(cd "$(dirname "$0")" && pwd)
AUTO=${AUTO:-$(command -v auto)}
work=${WORK_BENCH_WORK:-${TMPDIR:-/tmp}/work-bench}
cap=${WORK_BENCH_CAP:-5}
results="${WORK_BENCH_RESULTS:-$bench/results}/runs"

if [ "${1:-}" != "one" ]; then
  plan=${1:-$bench/plan.txt}
  jobs=${2:-4}
  [ -x "$AUTO" ] || { echo "no auto binary: install auto or set AUTO" >&2; exit 2; }
  mkdir -p "$work" "$results"
  "$AUTO" --version > "$results/../auto-version.txt"
  claude --version > "$results/../claude-version.txt" 2>/dev/null || true
  grep -v '^[[:space:]]*#' "$plan" | grep . | xargs -P "$jobs" -L 1 sh "$bench/run.sh" one
  exit 0
fi

task=$2 arm=$3 rep=$4
id="$task.$arm.$rep"
t="$bench/tasks/$task"
[ -d "$t/repo" ] || { echo "no task $task" >&2; exit 2; }
kind=$(cat "$t/kind")
rel="$bench/relevant/$task.txt"
w="$work/$id/work"
out="$results/$id"
hist="$work/history-$id"
rm -rf "$work/$id" "$out" "$hist"
mkdir -p "$w" "$out" "$hist"
cp -R "$t/repo/." "$w/"
git -C "$w" init -q
git -C "$w" add -A
git -C "$w" -c user.email=bench@example.com -c user.name=bench commit -q -m "task $task"

case "$arm" in
  single|subagent|auto|inline) flow="${kind}_$arm" ;;
  auto_check) flow="${kind}_check" ;;
  # Ten files per agent (--batch 10), four agents at a time.
  auto_batch) flow="${kind}_batched" ;;
  *) echo "unknown arm $arm" >&2; exit 2 ;;
esac
# The batch task's auto arm is one run per file, four at a time; every other
# run works on the whole folder.
if [ "$kind:$arm" = "batch:auto" ]; then
  set -- --path 'configs/*.ini' --each --jobs 4
elif [ "$kind:$arm" = "batch:auto_batch" ]; then
  set -- --path 'configs/*.ini' --batch 10 --jobs 4
else
  set -- --path .
fi
export AUTO_HISTORY_DIR="$hist"
# A main agent that runs auto itself (Part 2, arm auto) finds this benchmark's
# flows through AUTO_HOME. Every arm gets the same 10-minute limit on one shell
# command (Claude Code's default is 2), since a nested auto run takes minutes.
export AUTO_HOME="$bench" BASH_DEFAULT_TIMEOUT_MS=600000 BASH_MAX_TIMEOUT_MS=1200000
task_text=$(cat "$t/task.txt")

started=$(date +%s)
( cd "$w" && "$AUTO" --home "$bench" "$flow" "$@" --var "task=$task_text" \
    --json --tag work-bench --max-cost "$cap" ) > "$out/report.json" 2> "$out/stderr.txt"
code=$?
ended=$(date +%s)

sh "$t/check.sh" "$w" > "$out/check.txt" 2>&1
check=$?
score=$(sed -n 's/^score \([0-9]*\)\/\([0-9]*\)$/\1 \2/p' "$out/check.txt" | tail -n 1)
git -C "$w" add -A 2>/dev/null
git -C "$w" diff --cached HEAD > "$out/diff.patch"
changed=$(git -C "$w" diff --cached HEAD --name-only | jq -R . | jq -sc .)
chain=$(jq -r '.chain_id // empty' "$out/report.json" 2>/dev/null)
if [ -n "$chain" ] && [ -d "$hist/$chain.handover" ]; then
  for f in "$hist/$chain.handover"/*/kat.json; do
    [ -f "$f" ] && cp "$f" "$out/link$(basename "$(dirname "$f")").kat.json"
  done
fi

# Every agent of the run, measured from Claude Code's transcripts (auto never
# reads them). Claude Code keeps a session at
# ~/.claude/projects/<work folder, non-alphanumerics as ->/<id>.jsonl and its
# subagents beside it, in <id>/subagents/ ($CLAUDE_CONFIG_DIR, when set, in
# place of ~/.claude).
proj="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/projects/$(cd "$w" && pwd -P | sed 's/[^A-Za-z0-9]/-/g')"
: > "$out/agents.jsonl"
jq -r '(if .kind == "chain" then [.links[] | .report] else [.] end)
       | to_entries[] | .key as $i | (.value // {}) | .units[]? | (.targets[0] // "") as $tg | .attempts[]? as $a
       | $a.steps[]? | select(.session) | "\($i) \($a.attempt) \(.session)"' "$out/report.json" 2>/dev/null \
| sort -u | while read -r link attempt session; do
  tr="$proj/$session.jsonl"
  [ -f "$tr" ] || continue
  case "$arm:$link" in
    auto:0) case "$kind" in batch) role=unit ;; triage|rollout|bugs|contracts) role=main ;; *) role=first ;; esac ;;
    auto:*) role=second ;;
    auto_batch:*) role=unit ;;
    subagent:*) role=main ;;
    *) role=solo ;;
  esac
  cp "$tr" "$out/link$link.a$attempt.$session.transcript.jsonl"
  sh "$bench/measure.sh" "$tr" "$rel" \
    | jq -c --arg role "$role" --argjson link "$link" --argjson attempt "$attempt" --arg session "$session" \
        '{role: $role, link: $link, attempt: $attempt, session: $session} + .' >> "$out/agents.jsonl"
  for sub in "$proj/$session"/subagents/*.jsonl; do
    [ -f "$sub" ] || continue
    name=$(basename "$sub" .jsonl)
    cp "$sub" "$out/link$link.a$attempt.$name.transcript.jsonl"
    sh "$bench/measure.sh" "$sub" "$rel" \
      | jq -c --arg name "$name" --argjson link "$link" --argjson attempt "$attempt" \
          '{role: "sub", link: $link, attempt: $attempt, session: $name} + .' >> "$out/agents.jsonl"
  done
done

# Runs a main agent started with auto itself (Part 2): every other record in
# the run's history folder. Their agents are measured as "worker"s, and their
# cost is added to the run's.
top=$(jq -r '.run_id // empty' "$out/report.json" 2>/dev/null)
nested_cost=0 nested_runs=0
for rec in "$hist"/*.json; do
  [ -f "$rec" ] || continue
  rid=$(jq -r '.id // empty' "$rec" 2>/dev/null)
  [ -n "$rid" ] && [ "$rid" != "$top" ] || continue
  case "$(jq -r '.flow // empty' "$rec")" in triage_log|migrate_module|fix_module|review_contract) ;; *) continue ;; esac
  nested_runs=$((nested_runs + 1))
  nested_cost=$(jq -n --argjson a "$nested_cost" --argjson b "$(jq '.usage.cost_usd // 0' "$rec")" '$a + $b')
  jq -r '.units[]? | .attempts[]? as $a | $a.steps[]? | select(.session) | "\($a.attempt) \(.session)"' "$rec" | sort -u \
  | while read -r attempt session; do
    tr="$proj/$session.jsonl"
    [ -f "$tr" ] || continue
    cp "$tr" "$out/nested.a$attempt.$session.transcript.jsonl"
    sh "$bench/measure.sh" "$tr" "$rel" \
      | jq -c --argjson attempt "$attempt" --arg session "$session" \
          '{role: "worker", link: 0, attempt: $attempt, session: $session} + .' >> "$out/agents.jsonl"
  done
done
if [ ! -s "$out/agents.jsonl" ] && jq -e '[.. | .session? // empty] | length > 0' "$out/report.json" > /dev/null 2>&1; then
  echo "warning: $id: no Claude Code transcript found in $proj (set CLAUDE_CONFIG_DIR if Claude Code keeps its files elsewhere); agents.jsonl is empty" >&2
fi

set -- $score
jq -n --arg task "$task" --arg kind "$kind" --arg arm "$arm" --argjson rep "$rep" --arg flow "$flow" \
  --argjson wall "$((ended - started))" --argjson exit "$code" \
  --argjson check_ok "$([ $check = 0 ] && echo true || echo false)" \
  --argjson score "${1:-0}" --argjson score_max "${2:-1}" \
  --argjson changed "$changed" --arg work "$w" \
  --argjson nested_cost "$nested_cost" --argjson nested_runs "$nested_runs" \
  '{task: $task, kind: $kind, arm: $arm, rep: $rep, flow: $flow, wall_s: $wall, auto_exit: $exit,
    check_ok: $check_ok, score: $score, score_max: $score_max, changed_files: $changed, work: $work,
    nested_runs: $nested_runs, nested_cost: $nested_cost}' > "$out/meta.json"
echo "$id: $([ $check = 0 ] && echo PASS || echo FAIL) score ${1:-?}/${2:-?} · auto exit $code · $((ended - started))s"
