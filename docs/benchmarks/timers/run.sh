#!/bin/bash
# Timer benchmark harness (bash + jq): repeated, time-triggered work.
#
#   bash run.sh [plan.txt] [jobs]       # every line of the plan, N at a time (default 5)
#   bash run.sh one <task> <arm> <rep>  # one run
#
# A run lasts about 12 to 18 minutes of wall time. At t=0 the harness starts a
# FEEDER, which drops the task's tickets into inbox/ at the times in
# schedule.txt (the agents never see the tickets in advance) and creates
# inbox/CLOSED at the end, and the MAIN AGENT: one Claude Code session
# (claude -p, the exact command auto builds for the arm's main_<arm> flow),
# given the task and the arm's way of doing the repeated work:
#   timer            starts `auto triage_new --every 1m ...` (a timer) and waits on it
#   timer_if         the same, with `--if 'sh tools/pending.sh'` (no agent unless work waits)
#   agent_loop_auto  polls itself (sleep 60) and runs `auto triage_new` when work waits
#   agent_loop       polls itself and triages the tickets itself
#   subagents        polls itself and starts a subagent per batch of waiting tickets
# Tasks: t1_inbox (checks every minute for 12 minutes; the main agent
# starts with an empty context), t2_inbox_ctx (the same; the main agent
# carries ~20k tokens of prior session context, as an agent mid-session
# does), t3_inbox_5m and t4_inbox_10m (checks every 5 or 10 minutes over 30
# or 60 minutes: long horizons, where an agent keeping the loop can lose
# track of it). A task's `params` file sets the interval and limits the arm
# texts and the harness use; a task with a `base` file reuses that task's
# tickets, key and check (and its own schedule and params when it has them).
# The main agents run outside auto (an agent started by auto may not start
# timers). Every worker run goes through auto into the run's own history.
# After the main agent ends (or is stopped at 20 minutes) the harness waits
# for the inbox to close and any timer to end (at most 18 minutes from t=0),
# stops whatever is still active (counted as stray), and scores the folder
# with the hidden check.
#
# Results: results/runs/<task>.<arm>.<rep>/ (main.json, the main transcript,
# arrivals.txt, check.json, worker run records, timer records, meta.json).
# Then: bash summarize.sh
#
# Environment: AUTO (the auto binary; default: the one on PATH),
# AUTO_BENCH_WORK (scratch folder), AUTO_BENCH_RESULTS (results folder).
set -u
bench=$(cd "$(dirname "$0")" && pwd)
AUTO=${AUTO:-$(command -v auto)}
work=${AUTO_BENCH_WORK:-${TMPDIR:-/tmp}/timer-bench}
results="${AUTO_BENCH_RESULTS:-$bench/results}/runs"

if [ "${1:-}" != "one" ]; then
  plan=${1:-$bench/plan.txt}
  jobs=${2:-5}
  [ -x "$AUTO" ] || { echo "no auto binary: install auto or set AUTO" >&2; exit 2; }
  mkdir -p "$work" "$results"
  "$AUTO" --version > "$results/../auto-version.txt"
  claude --version > "$results/../claude-version.txt" 2>/dev/null || true
  grep -v '^[[:space:]]*#' "$plan" | grep . | xargs -P "$jobs" -L 1 bash "$bench/run.sh" one
  exit 0
fi

task=$2 arm=$3 rep=$4
t="$bench/tasks/$task"
# A task with a `base` file is its base task plus a prior context for the
# main agent (make_context.sh), given as an appended system prompt.
context="" context_maker="" own="$t"
if [ -f "$t/base" ]; then
  [ -f "$t/make_context.sh" ] && context_maker="$t/make_context.sh"
  t="$bench/tasks/$(cat "$t/base")"
fi
# The task's own schedule and parameters, else its base task's.
schedule="$own/schedule.txt"; [ -f "$schedule" ] || schedule="$t/schedule.txt"
params="$own/params"; [ -f "$params" ] || params="$t/params"
# shellcheck disable=SC1090
. "$params"
case "$arm" in timer|timer_if|agent_loop_auto|agent_loop|subagents) ;; *) echo "unknown arm $arm" >&2; exit 2 ;; esac
id="$task.$arm.$rep"
base="$work/$id" out="$results/$id"
w="$base/work" hist="$base/hist"
rm -rf "$base" "$out"
mkdir -p "$w" "$hist" "$out" "$base/bin"
cp -R "$t/repo/." "$w/"
ln -sf "$AUTO" "$base/bin/auto"
export PATH="$base/bin:$PATH" AUTO_HOME="$bench" AUTO_HISTORY_DIR="$hist"
# Room for the arm's `sleep` between checks (Claude Code's Bash timeout).
export BASH_DEFAULT_TIMEOUT_MS=$(( SLEEP >= 300 ? 900000 : 600000 )) BASH_MAX_TIMEOUT_MS=1200000 NO_COLOR=1
unset AUTO_DEPTH AUTO_TIMER AUTO_TAGS AUTO_TEST_TIMER_MIN_SECS

# The main agent's command: what auto would run for main_<arm> (no live-note hook).
cmd=()
while IFS= read -r a; do cmd+=("$a"); done < <(
  cd "$w" && "$AUTO" --home "$bench" "main_$arm" --var task=x --dry-run --json \
    | jq -r '.steps[0].command | ([.program] + (.args | . as $a | [range(0; length)] | map(select($a[.] != "--settings" and (. == 0 or $a[. - 1] != "--settings"))) | map($a[.]))) | .[]')
cmd+=("--output-format" "json")
if [ -n "${context_maker:-}" ]; then
  context="$base/context.md"
  sh "$context_maker" "$context"
  cmd+=("--append-system-prompt-file" "$context")
fi
# The arm's text with the task's parameters filled in.
render() {
  local text
  text=$(cat "$1")
  for k in ARRIVE REACT WINDOW EVERY TIMES FOR WAIT SLEEP CADENCE; do
    text=${text//"{{$k}}"/${!k}}
  done
  printf '%s' "$text"
}
prompt="$(render "$bench/arms/common.txt")

$(render "$bench/arms/$arm.txt")"

t0=$(date +%s)
# ---- the feeder ----
(
  grep -v '^[[:space:]]*#' "$schedule" | grep . | while read -r at what; do
    now=$(date +%s); [ $((t0 + at)) -gt "$now" ] && sleep $((t0 + at - now))
    if [ "$what" = CLOSED ]; then touch "$w/inbox/CLOSED"; echo "$(date +%s) CLOSED" >> "$out/arrivals.txt"
    else cp "$t/tickets/$what.md" "$w/inbox/$what.md"; echo "$(date +%s) $what" >> "$out/arrivals.txt"; fi
  done
) &
feeder=$!

# ---- the main agent ----
# The prompt cache: 5 minutes, as auto gives its own agents (t1, t2), or
# Claude Code's own default, as an interactive session has (CACHE_DEFAULT).
if [ "$CACHE_DEFAULT" = 1 ]; then ttl=(env -u CLAUDE_CODE_PROMPT_CACHE_TTL); else ttl=(env CLAUDE_CODE_PROMPT_CACHE_TTL=5m); fi
( cd "$w" && printf '%s' "$prompt" | "${ttl[@]}" "${cmd[@]}" > "$out/main.json" 2> "$out/main.stderr" ) &
main=$!
while kill -0 "$main" 2>/dev/null && [ $(( $(date +%s) - t0 )) -lt "$MAIN_LIMIT" ]; do sleep 2; done
main_killed=false
if kill -0 "$main" 2>/dev/null; then pkill -INT -P "$main" 2>/dev/null; sleep 3; pkill -P "$main" 2>/dev/null; kill "$main" 2>/dev/null; main_killed=true; fi
wait "$main" 2>/dev/null
main_end=$(date +%s)

# ---- wait for the inbox to close and timers to end ----
active_timers() { cat "$hist"/timers/*.json 2>/dev/null | jq -r 'select(.status != "ended") | .id' 2>/dev/null; }
while [ $(( $(date +%s) - t0 )) -lt "$END_LIMIT" ]; do
  closed=false; [ -f "$w/inbox/CLOSED" ] && closed=true
  if $closed && [ -z "$(cd "$w" && "$AUTO" timer list --active --json 2>/dev/null | jq -r '.timers[].id')" ]; then break; fi
  sleep 5
done
stray=0
for tid in $(cd "$w" && "$AUTO" timer list --active --json 2>/dev/null | jq -r '.timers[].id'); do
  (cd "$w" && "$AUTO" timer stop "$tid" --now >/dev/null 2>&1); stray=$((stray + 1))
done
kill "$feeder" 2>/dev/null; wait "$feeder" 2>/dev/null
end=$(date +%s)

# ---- score and measure ----
bash "$t/check.sh" "$w" "$out/arrivals.txt" "$t/key.json" > "$out/check.json"
mkdir -p "$out/worker-runs" "$out/timers"
cp "$hist"/*.json "$out/worker-runs/" 2>/dev/null
cp "$hist"/timers/*.json "$out/timers/" 2>/dev/null
# auto's usage.input_tokens already counts the cache reads and writes
# (cache_read_tokens and cache_write_tokens are its parts).
workers=$(cat "$hist"/*.json 2>/dev/null | jq -s -c '
  map(select(.kind == "flow" and (.parent // null) == null))
  | {runs: length,
     cost: (map(.usage.cost_usd // 0) | add // 0),
     input_tokens: (map(.usage.input_tokens // 0) | add // 0),
     idle: (map(select([.units[]?.attempts[-1].steps[-1].output // "" | test("nothing to triage"; "i")] | any)) | length),
     started_after_close: 0}')
[ -n "$workers" ] || workers='{"runs":0,"cost":0,"input_tokens":0,"idle":0}'
session=$(jq -r '.session_id // empty' "$out/main.json" 2>/dev/null)
main_cost=$(jq '.total_cost_usd // 0' "$out/main.json" 2>/dev/null || echo 0)
main_turns_reported=$(jq '.num_turns // null' "$out/main.json" 2>/dev/null || echo null)
proj="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/projects/$(cd "$w" && pwd -P | sed 's/[^A-Za-z0-9]/-/g')"
main_measure='{}'
checks='{"checks":0,"max_gap_s":null}'
if [ -n "$session" ] && [ -f "$proj/$session.jsonl" ]; then
  cp "$proj/$session.jsonl" "$out/main.transcript.jsonl"
  main_measure=$(sh "$bench/../automation/measure.sh" "$proj/$session.jsonl" "$bench/relevant.txt" 2>/dev/null || echo '{}')
  # Persistence: when the main agent itself looked at the inbox (a call
  # running pending.sh), and the longest stretch without a look.
  checks=$(jq -s -c --argjson t0 "$t0" '
    [.[] | select(.type == "assistant") | . as $l | .message.content[]?
     | select(.type == "tool_use" and ((.input.command // "") | test("pending\\.sh")))
     | $l.timestamp | sub("\\.[0-9]+Z$"; "Z") | fromdateiso8601] | unique
    | {checks: length,
       max_gap_s: (([$t0] + .) as $a | [range(1; $a | length)] | map($a[.] - $a[. - 1]) | max)}' \
    "$proj/$session.jsonl" 2>/dev/null || echo '{"checks":0,"max_gap_s":null}')
  # Subagent transcripts (Claude Code keeps them next to the session).
  [ -d "$proj/$session/subagents" ] && cp -R "$proj/$session/subagents" "$out/subagents"
elif [ -n "$session" ]; then
  echo "warning: $id: no Claude Code transcript found in $proj (set CLAUDE_CONFIG_DIR if Claude Code keeps its files elsewhere); the main agent's token measures are missing" >&2
fi
closed_at=$(awk '$2 == "CLOSED" {print $1}' "$out/arrivals.txt")
jq -n --arg task "$task" --arg arm "$arm" --argjson rep "$rep" \
  --argjson t0 "$t0" --argjson main_end "$main_end" --argjson end "$end" --argjson closed_at "${closed_at:-null}" \
  --argjson main_killed "$main_killed" --argjson stray "$stray" \
  --argjson main_cost "$main_cost" --argjson main_turns_reported "$main_turns_reported" \
  --argjson main "$main_measure" --argjson workers "$workers" --argjson check "$(cat "$out/check.json")" \
  --argjson looks "$checks" --arg every "$EVERY" \
  --argjson timers "$(cat "$hist"/timers/*.json 2>/dev/null | jq -s -c 'map({id, end: .end.reason, runs: (.runs | length), skipped, ticks, spent})' 2>/dev/null || echo '[]')" \
  '{task: $task, arm: $arm, rep: $rep,
    wall_s: ($end - $t0), main_s: ($main_end - $t0),
    main_ended_before_close: ($closed_at != null and $main_end < $closed_at), main_killed: $main_killed,
    stray_timers: $stray,
    cost: (($main_cost + $workers.cost) * 10000 | round / 10000), main_cost: $main_cost, worker_cost: $workers.cost,
    main_turns: ($main.turns // $main_turns_reported), main_ctx_peak: ($main.ctx_peak // null), main_ctx_sum: ($main.ctx_sum // null),
    main_out_tokens: ($main.out_tokens // null), main_tool_calls: ($main.tool_calls // null), main_by_tool: ($main.by_tool // null),
    subagents: (($main.by_tool.Agent // 0) + ($main.by_tool.Task // 0)),
    worker_runs: $workers.runs, idle_worker_runs: $workers.idle, worker_input_tokens: $workers.input_tokens,
    timers: $timers,
    main_checks: $looks.checks, main_max_gap_s: $looks.max_gap_s, every: $every,
    triaged: $check.triaged, correct: $check.correct, missed: $check.missed,
    latency_mean_s: $check.latency_mean_s, latency_max_s: $check.latency_max_s}' > "$out/meta.json"
echo "$id: $(jq -r '"\(.correct)/6 correct · \(.missed) missed · latency \(.latency_mean_s)s (max \(.latency_max_s)s) · $\(.cost) · main \(.main_turns) turns · \(.worker_runs) worker runs (\(.idle_worker_runs) idle) · \(.subagents) subagents · stray \(.stray_timers)"' "$out/meta.json")"
