#!/bin/sh
# Rebuild an orders.csv from a worker log (the "submitted" lines), for
# re-running a night by hand: sh bin/replay.sh logs/worker.log > orders.csv
set -eu
awk '/ INFO  submit / {
  for (i = 1; i <= NF; i++) { split($i, kv, "="); f[kv[1]] = kv[2] }
  printf "%s,%s,%s,%s\n", f["order"], f["customer"], f["day"], f["amount"]
}' "${1:?worker log}"
