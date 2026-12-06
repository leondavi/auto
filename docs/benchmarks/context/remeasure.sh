#!/bin/sh
# Measure every run again from the transcripts it kept (after a change to
# measure.sh), keeping each agent's role, link and attempt.
#   sh remeasure.sh [results-dir]
set -eu
bench=$(cd "$(dirname "$0")" && pwd)
res=${1:-$bench/results}
for d in "$res"/runs/*/; do
  d=${d%/}
  [ -f "$d/agents.jsonl" ] || continue
  task=$(jq -r .task "$d/meta.json")
  jq -c . "$d/agents.jsonl" | while read -r a; do
    link=$(echo "$a" | jq -r .link) attempt=$(echo "$a" | jq -r .attempt)
    if [ "$(echo "$a" | jq -r .role)" = sub ]; then
      tr="$d/link$link.a$attempt.$(echo "$a" | jq -r .session).transcript.jsonl"
    else
      tr="$d/link$link.a$attempt.transcript.jsonl"
    fi
    keep=$(echo "$a" | jq -c '{role, link, attempt, session} + (if has("asked_model") then {asked_model, picked} else {} end)')
    sh "$bench/measure.sh" "$tr" "$bench/relevant/$task.txt" | jq -c --argjson k "$keep" '$k + .'
  done > "$d/agents.new" && mv "$d/agents.new" "$d/agents.jsonl"
done
echo remeasured
