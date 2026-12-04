#!/bin/sh
# Regenerate repo/logs/ingest-2026-11-30.log (deterministic; the log is
# committed, this only documents how it was made). POSIX sh + awk.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
awk 'BEGIN {
  seed = 20261130
  # the needle: rows whose amount has a thousands separator
  split("1,204.50 2,310.00 1,050.75 3,999.99 1,120.00 1,486.20 5,000.00 1,333.33 2,017.48", needle, " ")
  split("0017 0031 0058 0072 0096 0113 0137 0151 0169", nb, " ")
  for (i in nb) needle_at[nb[i]] = needle[i]
  t = 2 * 3600
  rows_total = 0; accepted_total = 0
  for (b = 1; b <= 260; b++) {
    batch = sprintf("%04d", b)
    rows = 150 + r(80)
    t += 3 + r(12); ts(); printf "INFO  fetch   batch=%s file=batch-%s.csv bytes=%d\n", batch, batch, rows * 41 + r(400)
    k = 2 + r(4)
    for (c = 1; c <= k; c++) { t += r(2); ts(); printf "DEBUG fetch   batch=%s chunk %d/%d received (%d bytes)\n", batch, c, k, 4096 + r(2000) }
    if (r(5) == 0) { t += 5; ts(); printf "WARN  mirror  timeout after 5000ms contacting mirror-%d, retrying (attempt 1/3)\n", 1 + r(3) }
    t += 1; ts(); printf "DEBUG cache   miss key=batch-%s, loading from disk\n", batch
    t += 1; ts(); printf "INFO  parse   batch=%s rows=%d\n", batch, rows
    drops = 0
    if (batch in needle_at) {
      t += 1; ts(); printf "WARN  parse   row=%d dropped: amount \"%s\" is not a number\n", 20 + r(120), needle_at[batch]; drops++
    }
    if (r(9) == 0) { t += 1; ts(); printf "WARN  parse   row=%d dropped: bad date \"\"\n", 10 + r(140); drops++ }
    if (r(23) == 0) { t += 1; ts(); printf "WARN  parse   row=%d dropped: empty id\n", 10 + r(140); drops++ }
    d = r(4)
    for (c = 1; c <= d; c++) { t += r(2); ts(); printf "WARN  dedupe  id=TX-%06d dropped: duplicate id\n", 100000 + r(899999); drops++ }
    if (r(7) == 0) { t += 2; ts(); printf "ERROR upload  archive returned HTTP 503, will retry in 30s\n" }
    if (r(6) == 0) { t += 1; ts(); printf "ERROR cache   stale entry evicted key=batch-%04d age=%ds\n", (b > 3 ? b - 3 : b), 3600 + r(7200) }
    t += 1; ts(); printf "DEBUG gc      heap=%dMB freed=%dMB pause=%dms\n", 180 + r(90), 20 + r(60), 3 + r(20)
    t += 1; ts(); printf "INFO  parse   batch=%s accepted=%d dropped=%d\n", batch, rows - drops, drops
    rows_total += rows; accepted_total += rows - drops
    if (b % 20 == 0) { t += 1; ts(); printf "INFO  progress %d/260 batches, %d rows accepted so far\n", b, accepted_total }
  }
  t += 4; ts(); printf "INFO  sum     total=1463391.02 records=%d\n", accepted_total
  t += 1; ts(); printf "INFO  upload  out/totals.txt archived\n"
  t += 1; ts(); printf "INFO  done    exit=0 rows_read=%d\n", rows_total
}
function r(n) { seed = (seed * 1103515245 + 12345) % 2147483648; return int(seed / 65536) % n }
function ts() { printf "2026-11-30T%02d:%02d:%02dZ ", int(t / 3600), int(t % 3600 / 60), t % 60 }
' > "$here/repo/logs/ingest-2026-11-30.log"
wc -c "$here/repo/logs/ingest-2026-11-30.log"
