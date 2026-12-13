#!/bin/sh
# Context benchmark harness (POSIX sh + jq).
#
#   sh run.sh [plan.txt] [jobs]        # every line of the plan, 3 at a time
#   sh run.sh one <task> <arm> <rep>   # one run
#
# Every agent is Claude Opus at the lowest effort with the smallest context
# window Claude Code allows (auto-compact at 100k tokens): auto.config.json
# passes --model opus --effort low --autocompact 100000 to every claude call,
# the subagent arm's prompt asks for an Opus subagent.
#
# A run copies the task's repository into a fresh git repository outside this
# checkout, runs the arm with auto (--json), runs the hidden check, and keeps
# what it left in results/runs/<task>.<arm>.<rep>/: auto's report, the diff,
# the check's output, any KAT packet, and agents.jsonl, one line per agent
# (each chain link, each subagent) measured from Claude Code's transcript by
# measure.sh. Then: sh summarize.sh
#
# Tasks come from tasks/ here, or from ../kat/tasks (the KAT benchmark's).
# Environment: AUTO (the auto binary), CTX_BENCH_WORK (scratch folder),
# CTX_BENCH_CAP (--max-cost per run in USD, default 5).
set -u
bench=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$bench/../../.." && pwd)
AUTO=${AUTO:-$root/target/release/auto}
work=${CTX_BENCH_WORK:-${TMPDIR:-/tmp}/ctx-bench}
cap=${CTX_BENCH_CAP:-5}
results="${CTX_BENCH_RESULTS:-$bench/results}/runs"

if [ "${1:-}" != "one" ]; then
  plan=${1:-$bench/plan.txt}
  jobs=${2:-3}
  [ -x "$AUTO" ] || { echo "build auto first: cargo build --release" >&2; exit 2; }
  mkdir -p "$work" "$results"
  "$AUTO" --version > "$results/../auto-version.txt"
  claude --version > "$results/../claude-version.txt" 2>/dev/null || true
  grep -v '^[[:space:]]*#' "$plan" | grep . | xargs -P "$jobs" -L 1 sh "$bench/run.sh" one
  exit 0
fi

task=$2 arm=$3 rep=$4
id="$task.$arm.$rep"
t="$bench/tasks/$task"
[ -d "$t/repo" ] || t="$bench/../kat/tasks/$task"
[ -d "$t/repo" ] || { echo "no task $task" >&2; exit 2; }
rel="$bench/relevant/$task.txt"
w="$work/$id/work"
out="$results/$id"
hist="$work/history"
rm -rf "$work/$id" "$out"
mkdir -p "$w" "$out" "$hist"
cp -R "$t/repo/." "$w/"
git -C "$w" init -q
git -C "$w" add -A
git -C "$w" -c user.email=bench@example.com -c user.name=bench commit -q -m "task $task"

case "$arm" in
  single)   flow=fix ;;
  subagent) flow=fix_subagent ;;
  auto)     flow=chain_auto ;;
  auto_kat) flow=chain_kat ;;
  *) echo "unknown arm $arm" >&2; exit 2 ;;
esac
export AUTO_HISTORY_DIR="$hist"
task_text=$(cat "$t/task.txt")

started=$(date +%s)
( cd "$w" && "$AUTO" --home "$bench" "$flow" --path . --var "task=$task_text" \
    --json --tag ctx-bench --max-cost "$cap" ) > "$out/report.json" 2> "$out/stderr.txt"
code=$?
ended=$(date +%s)

sh "$t/check.sh" "$w" > "$out/check.txt" 2>&1
check=$?
git -C "$w" add -A -- . ':!findings.md' 2>/dev/null
git -C "$w" diff --cached HEAD > "$out/diff.patch"
changed=$(git -C "$w" diff --cached HEAD --name-only | jq -R . | jq -sc .)
[ -f "$w/findings.md" ] && cp "$w/findings.md" "$out/findings.md"
chain=$(jq -r '.chain_id // empty' "$out/report.json" 2>/dev/null)
if [ -n "$chain" ] && [ -d "$hist/$chain.handover" ]; then
  for f in "$hist/$chain.handover"/*/kat.json; do
    [ -f "$f" ] && cp "$f" "$out/link$(basename "$(dirname "$f")").kat.json"
  done
fi

# Every agent of the run, measured from Claude Code's transcripts (auto never
# reads them): auto's report names each step's conversation id; Claude Code
# keeps it at ~/.claude/projects/<work folder, non-alphanumerics as ->/<id>.jsonl
# and a subagent's beside it, in <id>/subagents/.
proj="$HOME/.claude/projects/$(cd "$w" && pwd -P | sed 's/[^A-Za-z0-9]/-/g')"
: > "$out/agents.jsonl"
jq -r '(if .kind == "chain" then [.links[] | .report] else [.] end)
       | to_entries[] | .key as $i | (.value // {}) | .units[]?.attempts[]? as $a
       | $a.steps[]? | select(.session) | "\($i) \($a.attempt) \(.session)"' "$out/report.json" 2>/dev/null \
| sort -u | while read -r link attempt session; do
  tr="$proj/$session.jsonl"
  [ -f "$tr" ] || continue
  case "$arm:$link" in
    auto*:0) role=investigator ;;
    auto*:*) role=fixer ;;
    subagent:*) role=main ;;
    *) role=solo ;;
  esac
  cp "$tr" "$out/link$link.a$attempt.transcript.jsonl"
  sh "$bench/measure.sh" "$tr" "$rel" \
    | jq -c --arg role "$role" --argjson link "$link" --argjson attempt "$attempt" --arg session "$session" \
        '{role: $role, link: $link, attempt: $attempt, session: $session} + .' >> "$out/agents.jsonl"
  for sub in "$proj/$session"/subagents/*.jsonl; do
    [ -f "$sub" ] || continue
    name=$(basename "$sub" .jsonl)
    cp "$sub" "$out/link$link.a$attempt.$name.transcript.jsonl"
    asked=$(jq -c '{asked_model: .model, picked: .pickedEffortModel}' "${sub%.jsonl}.meta.json" 2>/dev/null || echo '{}')
    sh "$bench/measure.sh" "$sub" "$rel" \
      | jq -c --arg name "$name" --argjson link "$link" --argjson attempt "$attempt" --argjson asked "$asked" \
          '{role: "sub", link: $link, attempt: $attempt, session: $name} + $asked + .' >> "$out/agents.jsonl"
  done
done

jq -n --arg task "$task" --arg arm "$arm" --argjson rep "$rep" --arg flow "$flow" \
  --argjson wall "$((ended - started))" --argjson exit "$code" \
  --argjson check_ok "$([ $check = 0 ] && echo true || echo false)" \
  --argjson changed "$changed" --arg work "$w" \
  '{task: $task, arm: $arm, rep: $rep, flow: $flow, wall_s: $wall, auto_exit: $exit,
    check_ok: $check_ok, changed_files: $changed, work: $work}' > "$out/meta.json"
echo "$id: check $([ $check = 0 ] && echo PASS || echo FAIL) · auto exit $code · $((ended - started))s"
