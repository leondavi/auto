#!/bin/sh
# "YYYY-MM-DD text" lines -> "REMIND YYYY-MM-DD text"; invalid dates are skipped.
. "$(dirname "$0")/dates.sh"
while IFS= read -r line || [ -n "$line" ]; do
  [ -z "$line" ] && continue
  date=${line%% *}
  text=${line#* }
  if valid_iso "$date"; then
    printf 'REMIND %s %s\n' "$date" "$text"
  fi
done
