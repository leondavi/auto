#!/bin/sh
# Print the weekly leaderboard.
# Usage: sh bin/leaderboard.sh [results-dir]
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
dir=${1:-$here/results}

cat "$dir"/*.txt \
  | sh "$here/lib/load.sh" \
  | sh "$here/lib/merge.sh" \
  | sh "$here/lib/rank.sh" \
  | sh "$here/lib/format.sh"
