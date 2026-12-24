#!/bin/sh
# KAT benchmark harness (POSIX sh + jq; no Python).
#
#   sh run.sh                      # the whole matrix in plan.txt, 6 at a time
#   sh run.sh plan.txt 4           # another plan, 4 at a time
#   sh run.sh one <task> <arm> <rep>
#
# Each run copies tasks/<task>/repo into a fresh git repository outside this
# checkout, runs the arm's flow or chain there with auto (--json, --tag
# kat-bench, --max-cost), then runs the hidden check tasks/<task>/check.sh,
# which the agents never see. Everything a run leaves is copied to
# results/runs/<task>.<arm>.<rep>/. Then: sh summarize.sh
#
# Environment:
#   AUTO            the auto binary (default: target/release/auto of this checkout)
#   KAT_BENCH_WORK  scratch folder for work copies and run history
#                   (default: ${TMPDIR:-/tmp}/kat-bench)
#   KAT_BENCH_CAP   --max-cost per chain in USD (default 2)
set -u
bench=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$bench/../../.." && pwd)
AUTO=${AUTO:-$root/target/release/auto}
work=${KAT_BENCH_WORK:-${TMPDIR:-/tmp}/kat-bench}
cap=${KAT_BENCH_CAP:-2}
results="${KAT_BENCH_RESULTS:-$bench/results}/runs"

if [ "${1:-}" != "one" ]; then
  plan=${1:-$bench/plan.txt}
  jobs=${2:-6}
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
w="$work/$id/work"
out="$results/$id"
hist="$work/history"
rm -rf "$work/$id" "$out"
mkdir -p "$w" "$out" "$hist"
cp -R "$t/repo/." "$w/"
git -C "$w" init -q
git -C "$w" add -A
git -C "$w" -c user.email=bench@example.com -c user.name=bench commit -q -m "task $task"

# Which flow, models and settings each arm uses.
path=.
[ "$task" = t4_polish ] && path=fragments
stub=
case "$task:$arm" in
  t4_polish:cold)       flow=write_notes; extra="--model sonnet" ;;
  t4_polish:subagent)   flow=write_notes_subagent; extra="--model sonnet" ;;
  t4_polish:prose)      flow=t4_files;    extra= ;;
  t4_polish:kat)        flow=t4_kat;      extra= ;;
  *:cold)               flow=fix;         extra="--model sonnet" ;;
  *:cold_haiku)         flow=fix;         extra="--model haiku" ;;
  *:subagent)           flow=fix_subagent; extra="--model sonnet" ;;
  *:subagent_rev)       flow=fix_subagent_rev; extra="--model haiku" ;;
  *:prose)              flow=arm_prose;   extra= ;;
  *:kat)                flow=arm_kat;     extra= ;;
  *:prose_stale)        flow=arm_prose_stale; extra= ;;
  *:kat_stale)          flow=arm_kat_stale;   extra= ;;
  *:prose_rev)          flow=arm_prose_rev; extra= ;;
  *:kat_rev)            flow=arm_kat_rev; extra= ;;
  *:prose_misled)       flow=arm_prose_misled; extra=; stub=prose ;;
  *:kat_misled)         flow=arm_kat_misled;   extra=; stub=kat ;;
  *:prose_misled_haiku) flow=arm_prose_misled_haiku; extra=; stub=prose ;;
  *:kat_misled_haiku)   flow=arm_kat_misled_haiku;   extra=; stub=kat ;;
  *) echo "unknown arm $arm for $task" >&2; exit 2 ;;
esac
case "$stub" in
  prose) export KAT_BENCH_FINDINGS="$t/misled/prose.txt" KAT_BENCH_REPLY="$bench/bin/prose-reply.txt" ;;
  kat)   export KAT_BENCH_REPLY="$t/misled/reply.md" ;;
esac
export AUTO_HISTORY_DIR="$hist"
export PATH="$bench/bin:$PATH"
task_text=$(cat "$t/task.txt")

started=$(date +%s)
# The stale arms' chains hold after the investigator: its link check waits
# for this file (outside the work folder), which the harness creates once
# the code has changed.
export KAT_BENCH_GATE="$work/$id/gate"
# shellcheck disable=SC2086
( cd "$w" && "$AUTO" --home "$bench" "$flow" --path "$path" --var "task=$task_text" \
    --json --tag kat-bench --max-cost "$cap" $extra ) > "$out/report.json" 2> "$out/stderr.txt"
code=$?
resume_code=
case "$arm" in
  *_stale)
    # The investigator finished and its findings were gated (KAT) or written
    # (findings.md), then the chain broke at the closed gate. The code moves
    # on, the gate opens, and the chain is resumed with --recheck: the
    # investigator isn't run again, its findings as they were go to the
    # fixer, which starts late.
    cp "$out/report.json" "$out/report.first.json"
    chain=$(jq -r '.chain_id // empty' "$out/report.first.json")
    sh "$t/stale.sh" "$w" > "$out/stale.txt" 2>&1
    touch "$KAT_BENCH_GATE"
    # --as-is: the files changed on purpose (auto refuses otherwise, since 0.3.0).
    ( cd "$w" && "$AUTO" --home "$bench" resume "$chain" --recheck --as-is --json --max-cost "$cap" ) \
      > "$out/report.json" 2> "$out/stderr.resume.txt"
    resume_code=$?
    ;;
esac
ended=$(date +%s)

sh "$t/check.sh" "$w" > "$out/check.txt" 2>&1
check=$?
git -C "$w" add -A -- . ':!findings.md' ':!notes.md' 2>/dev/null
git -C "$w" diff --cached HEAD --stat > "$out/diff.stat"
git -C "$w" diff --cached HEAD > "$out/diff.patch"
changed=$(git -C "$w" diff --cached HEAD --name-only | jq -R . | jq -sc .)
[ -f "$w/findings.md" ] && cp "$w/findings.md" "$out/findings.md"
[ -f "$w/notes.md" ] && cp "$w/notes.md" "$out/notes.md"

# KAT packets and gate notes of this chain (and of its resume).
for c in $(jq -r '.chain_id // empty' "$out/report.json" "$out/report.first.json" 2>/dev/null | sort -u); do
  [ -d "$hist/$c.handover" ] || continue
  for f in "$hist/$c.handover"/*/kat.json "$hist/$c.handover"/*/kat.raw.txt; do
    [ -f "$f" ] || continue
    link=$(basename "$(dirname "$f")")
    cp "$f" "$out/link$link.$(basename "$f")"
  done
done

# Claude Code's own transcripts (not read by auto): the tool calls each agent
# made, its model, and the prompt it started from. auto records each step's
# conversation id ("session"); Claude Code keeps the transcript under
# ~/.claude/projects/<work folder with every non-alphanumeric as ->/<id>.jsonl
# ($CLAUDE_CONFIG_DIR, when set, in place of ~/.claude).
proj="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/projects/$(cd "$w" && pwd -P | sed 's/[^A-Za-z0-9]/-/g')"
for r in "$out/report.first.json" "$out/report.json"; do
  [ -f "$r" ] || continue
  jq -r '(if .kind == "chain" then [.links[] | .report] else [.] end)
         | to_entries[] | .key as $i | (.value // {}) | .units[]?.attempts[]? as $a
         | $a.steps[]? | select(.session) | "\($i) \($a.attempt) \(.session)"' "$r"
done | sort -u | while read -r link attempt session; do
  tr="$proj/$session.jsonl"
  [ -f "$tr" ] || continue
  base="$out/link$link.a$attempt"
  jq -c 'select(.type == "assistant") | .message.content[]? | select(.type == "tool_use")
         | {name, input: (.input | tostring | .[0:300])}' "$tr" > "$base.tools.jsonl"
  jq -r 'select(.type == "assistant") | .message.model // empty' "$tr" | grep -v '^<' | head -n 1 > "$base.model.txt"
  jq -rs '[.[] | select(.type == "user")][0].message.content
          | if type == "string" then . else ([.[]? | select(.type == "text") | .text] | join("\n")) end' \
    "$tr" > "$base.prompt.txt"
done
if ! ls "$out"/link*.tools.jsonl > /dev/null 2>&1 \
   && jq -e '[.. | .session? // empty] | length > 0' "$out/report.json" > /dev/null 2>&1; then
  echo "warning: $id: no Claude Code transcript found in $proj (set CLAUDE_CONFIG_DIR if Claude Code keeps its files elsewhere)" >&2
fi

jq -n --arg task "$task" --arg arm "$arm" --argjson rep "$rep" --arg flow "$flow" \
  --arg extra "$extra" --argjson wall "$((ended - started))" --argjson exit "$code" \
  --arg resume_exit "$resume_code" --argjson check_ok "$([ $check = 0 ] && echo true || echo false)" \
  --argjson changed "$changed" --arg work "$w" \
  '{task: $task, arm: $arm, rep: $rep, flow: $flow, extra: $extra, wall_s: $wall,
    auto_exit: $exit, resume_exit: ($resume_exit | if . == "" then null else tonumber end),
    check_ok: $check_ok, changed_files: $changed, work: $work}' > "$out/meta.json"
echo "$id: check $([ $check = 0 ] && echo PASS || echo FAIL) · auto exit $code · $((ended - started))s"
