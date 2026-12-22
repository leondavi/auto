#!/bin/bash
# Hidden check: score a work folder against the key.
#   bash check.sh <work> <arrivals.txt> <key.json>   -> one JSON object
# arrivals.txt: "<epoch seconds> <ticket>" per line, written by the feeder.
w=$1 arrivals=$2 key=$3
mtime() { stat -f %m "$1" 2>/dev/null || stat -c %Y "$1"; }
per="[]"
for t in $(jq -r 'keys[]' "$key"); do
  want=$(jq -r --arg t "$t" '.[$t]' "$key")
  arrived=$(awk -v t="$t" '$2 == t {print $1}' "$arrivals")
  f="$w/triage/$t.md"
  if [ -f "$f" ] && [ -n "$arrived" ]; then
    got=$(grep -i -m1 '^label:' "$f" | sed 's/^[Ll]abel:[[:space:]]*//; s/[[:space:]`]*$//' | tr 'A-Z' 'a-z')
    lat=$(( $(mtime "$f") - arrived ))
    per=$(jq -c --arg t "$t" --arg want "$want" --arg got "$got" --argjson lat "$lat" \
      '. + [{ticket: $t, triaged: true, label: $got, correct: ($got == $want), latency_s: $lat}]' <<< "$per")
  else
    per=$(jq -c --arg t "$t" --arg arrived "${arrived:-}" \
      '. + [{ticket: $t, triaged: false, arrived: ($arrived != ""), correct: false, latency_s: null}]' <<< "$per")
  fi
done
jq -c '{tickets: length, triaged: (map(select(.triaged)) | length), correct: (map(select(.correct)) | length),
        missed: (map(select(.triaged | not)) | length),
        latency_mean_s: ([.[].latency_s | numbers] | if length > 0 then (add / length | . * 10 | round / 10) else null end),
        latency_max_s: ([.[].latency_s | numbers] | max), per: .}' <<< "$per"
