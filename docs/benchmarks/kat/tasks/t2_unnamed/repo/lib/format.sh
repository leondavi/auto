#!/bin/sh
# "name<TAB>points" (already ordered) -> numbered leaderboard lines.
awk -F'\t' '{ printf "%2d. %-22s %5d\n", NR, $1, $2 }'
