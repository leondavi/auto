#!/bin/sh
# Print reminders.
# Usage: sh bin/remind.sh <export.csv>...      calendar exports (date,text)
#        sh bin/remind.sh --iso <entries.txt>  "YYYY-MM-DD text" lines
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
if [ "${1:-}" = "--iso" ]; then
  shift
  cat "$@" | sh "$here/lib/schedule.sh"
else
  sh "$here/lib/import.sh" "$@" | sh "$here/lib/schedule.sh"
fi
