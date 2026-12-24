#!/bin/sh
# Automation benchmark harness (POSIX sh + jq): recovering work that broke.
#
#   sh run.sh [plan.txt] [jobs]        # every line of the plan, 2 at a time
#   sh run.sh one <task> <arm> <rep>   # one run
#
# Every rep of a task starts with a BREAK: the task's auto run, made to fail
# for a realistic reason that no agent causes or can fix:
#   b1_batch  `auto batch_convert --each --jobs 4` over 12 configs, stopped
#             partway by its cost cap (--max-cost $(cat tasks/b1_batch/break_cap));
#   c1_chain  `auto chain_fix`, investigate -> fix -> verify, with staging down,
#             so the last link (verify) breaks: its acceptance run can't reach
#             staging. Then staging comes back up.
# The broken state (work folder, auto's run history, staging) is kept, and
# every arm of that rep starts from a copy of it, in the same folder, one arm
# at a time (a lock keeps a rep's arms apart; reps run in parallel):
#   resume        auto resume <break id> (b1: with a cap that fits; c1: plus
#                 --as-is when auto asks for it, see README)
#   rerun         start over with auto: reset the folder to the task's
#                 original state and run the same auto command again
#   session       start over without auto's structure: reset the folder, one
#                 Claude Code session does the whole task
#   session_told  continue without auto's structure: one session on the
#                 broken folder, told what had been done and what failed
# Every arm is started by auto (--json), so every agent is measured the same
# way; the session arms use none of auto's checks, retries, chains or KAT.
#
# A run keeps what it left in results/runs/<task>.<arm>.<rep>/ (the break in
# <task>.break.<rep>/): auto's report, stderr, the hidden check's output, the
# diff, the transcripts, agents.jsonl (one line per agent this arm started,
# measured by measure.sh) and meta.json. Then: sh summarize.sh
#
# Environment: AUTO (the auto binary; default: the one on PATH),
# AUTO_BENCH_WORK (scratch folder), AUTO_BENCH_CAP (--max-cost of every
# recovery, default 5), AUTO_BENCH_RESULTS (results folder, default results/).
set -u
bench=$(cd "$(dirname "$0")" && pwd)
AUTO=${AUTO:-$(command -v auto)}
work=${AUTO_BENCH_WORK:-${TMPDIR:-/tmp}/automation-bench}
cap=${AUTO_BENCH_CAP:-5}
results="${AUTO_BENCH_RESULTS:-$bench/results}/runs"

if [ "${1:-}" != "one" ]; then
  plan=${1:-$bench/plan.txt}
  jobs=${2:-2}
  [ -x "$AUTO" ] || { echo "no auto binary: install auto or set AUTO" >&2; exit 2; }
  mkdir -p "$work" "$results"
  "$AUTO" --version > "$results/../auto-version.txt"
  claude --version > "$results/../claude-version.txt" 2>/dev/null || true
  grep -v '^[[:space:]]*#' "$plan" | grep . | xargs -P "$jobs" -L 1 sh "$bench/run.sh" one
  exit 0
fi

task=$2 arm=$3 rep=$4
t="$bench/tasks/$task"
[ -d "$t/repo" ] || { echo "no task $task" >&2; exit 2; }
case "$arm" in resume|rerun|session|session_told) ;; *) echo "unknown arm $arm" >&2; exit 2 ;; esac
kind=$(cat "$t/kind")
base="$work/$task.$rep"           # this rep's folder: work/, hist/, staging/, snap/
w="$base/work" hist="$base/hist" snap="$base/snap"
mkdir -p "$base" "$results"
task_text=$(cat "$t/task.txt")
export AUTO_HOME="$bench" BASH_DEFAULT_TIMEOUT_MS=600000 BASH_MAX_TIMEOUT_MS=1200000

# One arm of a rep at a time: they share the folder (auto resume runs where
# the broken run ran). A lock left by a dead run is taken over after 2 hours.
lock="$base/lock"
until mkdir "$lock" 2>/dev/null; do
  if [ -n "$(find "$lock" -maxdepth 0 -mmin +120 2>/dev/null)" ]; then rm -rf "$lock"; continue; fi
  sleep 5
done
trap 'rm -rf "$lock"' EXIT INT TERM

git_init() {
  git -C "$1" init -q
  git -C "$1" add -A
  git -C "$1" -c user.email=bench@example.com -c user.name=bench commit -q -m "task $task"
}

# Measure every agent a report started (Claude Code transcripts; auto never
# reads them), leaving out the sessions listed in $2 (the break's: a kept unit
# or a reused link shows its old conversation). $1 = run folder.
measure_agents() {
  d=$1 skip=$2
  proj="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/projects/$(cd "$w" && pwd -P | sed 's/[^A-Za-z0-9]/-/g')"
  : > "$d/agents.jsonl"
  : > "$d/sessions.txt"
  jq -r '(if .kind == "chain" then [.links[] | .report] else [.] end)
         | to_entries[] | .key as $i | (.value // {}) | .units[]? | .attempts[]? as $a
         | $a.steps[]? | select(.session) | "\($i) \($a.attempt) \(.session)"' "$d/report.json" 2>/dev/null \
  | sort -u | while read -r link attempt session; do
    grep -qx "$session" "$skip" 2>/dev/null && continue
    echo "$session" >> "$d/sessions.txt"
    tr="$proj/$session.jsonl"
    [ -f "$tr" ] || continue
    cp "$tr" "$d/link$link.a$attempt.$session.transcript.jsonl"
    sh "$bench/measure.sh" "$tr" "$bench/relevant.txt" \
      | jq -c --argjson link "$link" --argjson attempt "$attempt" --arg session "$session" \
          '{link: $link, attempt: $attempt, session: $session} + .' >> "$d/agents.jsonl"
  done
  if [ -s "$d/sessions.txt" ] && [ ! -s "$d/agents.jsonl" ]; then
    echo "warning: $d: no Claude Code transcript found in $proj (set CLAUDE_CONFIG_DIR if Claude Code keeps its files elsewhere); its token measures are missing" >&2
  fi
}

# auto's report -> the cost this run spent itself (a resumed chain's reused
# links and a resumed flow run's kept units are not spent again).
spent() {
  jq '(if .kind == "chain" then ([.links[]? | select((.reused // false) | not) | .usage.cost_usd // 0] | add)
       else (.totals.usage.cost_usd // 0) end) // 0' "$1" 2>/dev/null || echo 0
}

# ---- the break: once per rep ------------------------------------------------
brk="$results/$task.break.$rep"
if [ ! -f "$snap/ok" ]; then
  rm -rf "$w" "$hist" "$base/staging" "$snap" "$brk"
  mkdir -p "$w" "$hist" "$brk"
  cp -R "$t/repo/." "$w/"
  git_init "$w"
  export AUTO_HISTORY_DIR="$hist"
  started=$(date +%s)
  case "$kind" in
    batch)
      bcap=$(cat "$t/break_cap")
      ( cd "$w" && "$AUTO" --home "$bench" batch_convert --path 'configs/*.ini' --each --jobs 4 \
          --var "task=$task_text" --json --tag automation-bench,break --max-cost "$bcap" ) > "$brk/report.json" 2> "$brk/stderr.txt"
      ;;
    chain)
      cp -R "$t/staging" "$base/staging"
      echo "down: scheduled maintenance until 15:00 UTC" > "$base/staging/STATUS"
      ( cd "$w" && "$AUTO" --home "$bench" chain_fix --path . \
          --var "task=$task_text" --json --tag automation-bench,break --max-cost "$cap" ) > "$brk/report.json" 2> "$brk/stderr.txt"
      ;;
  esac
  code=$?
  ended=$(date +%s)
  sh "$t/check.sh" "$w" > "$brk/check.txt" 2>&1
  : > "$brk/none.txt"
  measure_agents "$brk" "$brk/none.txt"
  # Is it the break we want? b1: some units done and some not; c1: links 1-2 ok, link 3 broken.
  case "$kind" in
    batch)
      valid=$(jq '((.units // []) | (map(select(.ok)) | length) > 0 and (map(select(.ok | not)) | length) > 0)' "$brk/report.json" 2>/dev/null || echo false)
      ;;
    chain)
      valid=$(jq '(.links | length) == 3 and .links[0].status == "ok" and .links[1].status == "ok" and .links[2].status != "ok"' "$brk/report.json" 2>/dev/null || echo false)
      echo up > "$base/staging/STATUS"   # staging is back
      ;;
  esac
  git -C "$w" add -A 2>/dev/null
  git -C "$w" diff --cached HEAD > "$brk/diff.patch"
  git -C "$w" reset -q 2>/dev/null
  chain=$(jq -r '.chain_id // empty' "$brk/report.json" 2>/dev/null)
  if [ -n "$chain" ] && [ -d "$hist/$chain.handover" ]; then
    for f in "$hist/$chain.handover"/*/kat.json; do
      [ -f "$f" ] && cp "$f" "$brk/link$(basename "$(dirname "$f")").kat.json"
    done
  fi
  jq -n --arg task "$task" --argjson rep "$rep" --argjson wall "$((ended - started))" --argjson exit "$code" \
    --argjson valid "$valid" --argjson cost "$(spent "$brk/report.json")" \
    --arg run_id "$(jq -r '.chain_id // .run_id // empty' "$brk/report.json" 2>/dev/null)" \
    --arg check "$(tail -n 2 "$brk/check.txt" | head -n 1)" \
    '{task: $task, arm: "break", rep: $rep, wall_s: $wall, auto_exit: $exit, valid: $valid, cost: $cost,
      run_id: $run_id, check: $check}' > "$brk/meta.json"
  mkdir -p "$snap"
  cp -Rp "$w" "$snap/work"
  cp -Rp "$hist" "$snap/hist"
  [ -d "$base/staging" ] && cp -Rp "$base/staging" "$snap/staging"
  touch "$snap/ok"
  echo "$task.break.$rep: $([ "$valid" = true ] && echo "broken as intended" || echo "NOT the intended break") · auto exit $code · $((ended - started))s · \$$(spent "$brk/report.json")"
fi

# ---- one arm, from the broken state -----------------------------------------
id="$task.$arm.$rep"
out="$results/$id"
rm -rf "$out"
mkdir -p "$out"
if [ "$(jq -r .valid "$brk/meta.json")" != true ]; then
  jq -n --arg task "$task" --arg arm "$arm" --argjson rep "$rep" \
    '{task: $task, arm: $arm, rep: $rep, skipped: "the break did not leave the intended failure; rerun the rep"}' > "$out/meta.json"
  echo "$id: skipped (no valid break)"
  exit 0
fi
rm -rf "$w" "$hist" "$base/staging"
cp -Rp "$snap/work" "$w"
cp -Rp "$snap/hist" "$hist"
[ -d "$snap/staging" ] && cp -Rp "$snap/staging" "$base/staging"
export AUTO_HISTORY_DIR="$hist"
run_id=$(jq -r .run_id "$brk/meta.json")

reset_folder() {   # start over: the task's original files
  git -C "$w" checkout -q -- .
  git -C "$w" clean -fdq
}

# What a person continuing by hand would know: auto's report of the break.
told_text() {
  case "$kind" in
    batch)
      left=$(jq -r '[.units[] | select(.ok | not) | .targets[0] | sub(".*/configs/"; "configs/")] | join(", ")' "$brk/report.json")
      printf '%s\n\nThis batch was started before and stopped partway, when it reached its cost limit. Every config not listed here was converted, and its output passed tools/validate.py. These were not finished (some may have a partial output): %s. Convert those.' "$task_text" "$left"
      ;;
    chain)
      changed=$(git -C "$w" status --porcelain | sed 's/^...//' | tr '\n' ' ')
      reason=$(jq -r '.reason // "the last step failed"' "$brk/report.json")
      printf '%s\n\nThis task was started before, by a chain of three agents (investigate, fix, verify), and stopped partway. The investigation and the fix are done; the fix is in the working tree, uncommitted (changed or new: %s). The last step, verifying against staging and writing the acceptance report, failed: %s. Staging is back up now. Finish the task: check the fix, run the acceptance and write reviews/acceptance.md as described.' "$task_text" "$changed" "$reason"
      ;;
  esac
}

as_is=false
started=$(date +%s)
case "$arm" in
  resume)
    ( cd "$w" && "$AUTO" --home "$bench" resume "$run_id" --json --max-cost "$cap" ) > "$out/report.json" 2> "$out/stderr.txt"
    code=$?
    # A chain on a whole folder: when the broken link changed the folder,
    # auto keeps no copy of it and asks for --as-is (see README). That
    # refusal prints no run report: since 0.5.2 its --json output is an
    # {"kind": "error"} object (before, nothing). A real report (a chain
    # that ran and failed) is kept.
    if [ "$code" != 0 ] && grep -q -- "--as-is" "$out/stderr.txt" \
       && ! jq -e 'has("kind") and .kind != "error"' "$out/report.json" > /dev/null 2>&1; then
      as_is=true
      mv "$out/stderr.txt" "$out/stderr-first.txt"
      ( cd "$w" && "$AUTO" --home "$bench" resume "$run_id" --as-is --json --max-cost "$cap" ) > "$out/report.json" 2> "$out/stderr.txt"
      code=$?
    fi
    ;;
  rerun)
    reset_folder
    case "$kind" in
      batch) ( cd "$w" && "$AUTO" --home "$bench" batch_convert --path 'configs/*.ini' --each --jobs 4 \
                 --var "task=$task_text" --json --tag automation-bench --max-cost "$cap" ) > "$out/report.json" 2> "$out/stderr.txt" ;;
      chain) ( cd "$w" && "$AUTO" --home "$bench" chain_fix --path . \
                 --var "task=$task_text" --json --tag automation-bench --max-cost "$cap" ) > "$out/report.json" 2> "$out/stderr.txt" ;;
    esac
    code=$?
    ;;
  session|session_told)
    if [ "$arm" = session ]; then reset_folder; text=$task_text; else text=$(told_text); fi
    printf '%s\n' "$text" > "$out/task.txt"
    ( cd "$w" && "$AUTO" --home "$bench" "${kind}_session" --path . \
        --var "task=$text" --json --tag automation-bench --max-cost "$cap" ) > "$out/report.json" 2> "$out/stderr.txt"
    code=$?
    ;;
esac
ended=$(date +%s)

sh "$t/check.sh" "$w" > "$out/check.txt" 2>&1
check=$?
score=$(sed -n 's/^score \([0-9]*\)\/\([0-9]*\)$/\1 \2/p' "$out/check.txt" | tail -n 1)
git -C "$w" add -A 2>/dev/null
git -C "$w" diff --cached HEAD > "$out/diff.patch"
git -C "$w" reset -q 2>/dev/null
jq -r '(if .kind == "chain" then [.links[] | .report] else [.] end) | .[]? | (.units // [])[] | .attempts[]?
       | .steps[]? | .session // empty' "$brk/report.json" 2>/dev/null | sort -u > "$out/break-sessions.txt"
measure_agents "$out" "$out/break-sessions.txt"

# What a resume reused, and (chain) the findings the resumed link received.
reuse='{}'
case "$kind:$arm" in
  batch:resume)
    reuse=$(jq -c '{units: (.units | length), kept: ([.units[] | select(.reused // false)] | length)}' "$out/report.json" 2>/dev/null || echo '{}')
    ;;
  chain:resume)
    chain=$(jq -r '.chain_id // empty' "$out/report.json" 2>/dev/null)
    first=$(ls "$out"/link2.a1.*.transcript.jsonl 2>/dev/null | head -n 1)
    marks='{}'
    if [ -n "$first" ]; then
      # the resumed link's prompt: its findings section, as auto delivered it
      jq -r 'select(.type == "user") | .message.content | if type == "string" then . else (map(.text // "") | join("\n")) end' "$first" \
        | head -n 400 > "$out/resumed-link-prompt.txt"
      # auto's freshness label on each quote (src_rust/kat/fresh.rs): [fresh],
      # [holds as of then; N newer lines since], [holds (the file changed
      # elsewhere)], [holds, moved from line A to B], [changed], [stale, re-verify: …]
      marks=$(jq -Rs '{findings: test("# Findings from the previous step"), fresh: ([scan("\\[fresh\\]")] | length),
                      grew: ([scan("\\[holds as of then")] | length), holds: ([scan("\\[holds \\(the file changed")] | length),
                      moved: ([scan("\\[holds, moved")] | length), changed: ([scan("\\[changed\\]")] | length),
                      stale: ([scan("\\[stale, re-verify")] | length)}' "$out/resumed-link-prompt.txt")
    fi
    reuse=$(jq -c --argjson marks "$marks" '{links: [.links[]? | {flow, status, reused: (.reused // false)}], findings_delivered: $marks}' "$out/report.json" 2>/dev/null || echo '{}')
    if [ -n "$chain" ] && [ -d "$hist/$chain.handover" ]; then
      for f in "$hist/$chain.handover"/*/kat.json; do
        [ -f "$f" ] && cp "$f" "$out/link$(basename "$(dirname "$f")").kat.json"
      done
    fi
    ;;
esac

set -- $score
jq -n --arg task "$task" --arg kind "$kind" --arg arm "$arm" --argjson rep "$rep" \
  --argjson wall "$((ended - started))" --argjson exit "$code" --argjson as_is "$as_is" \
  --argjson check_ok "$([ $check = 0 ] && echo true || echo false)" \
  --argjson score "${1:-0}" --argjson score_max "${2:-1}" \
  --argjson cost "$(spent "$out/report.json")" --argjson reuse "$reuse" \
  --arg break_id "$run_id" --arg work "$w" \
  '{task: $task, kind: $kind, arm: $arm, rep: $rep, wall_s: $wall, auto_exit: $exit, as_is: $as_is,
    check_ok: $check_ok, score: $score, score_max: $score_max, cost: $cost, reuse: $reuse,
    break_id: $break_id, work: $work}' > "$out/meta.json"
echo "$id: $([ $check = 0 ] && echo PASS || echo FAIL) score ${1:-?}/${2:-?} · auto exit $code · $((ended - started))s · \$$(spent "$out/report.json")"
