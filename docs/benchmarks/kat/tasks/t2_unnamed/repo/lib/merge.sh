#!/bin/sh
# Add up each player's points across games: "name<TAB>points" -> one line per player.
awk -F'\t' '
NF == 2 && $2 ~ /^[0-9]+$/ { pts[$1] += $2; next }
{ printf "merge: skipped malformed line: %s\n", $0 > "/dev/stderr" }
END { for (p in pts) printf "%s\t%d\n", p, pts[p] }
'
