# Findings

- **Summary:** The cause is a timezone bug, not rounding. `day_window` reads each store's UTC offset but never applies it, so every store's "day" is the UTC day. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` — `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")` reads the offset (SYD=39600).
2. `lib/window.sh:6-7` — `  start=$2` and `  end=$(( $2 + 86400 ))`. `offset` is never used, so the window is the UTC day. README says a store's day runs from its local midnight to the next one.
3. `bin/report.sh:12` filters `$1 >= a && $1 < b` using that window. Callers pass the day's UTC midnight (`bin/report.sh:7`).
4. Reproduced: `sh bin/report.sh SYD 1796256000` (2026-12-03 UTC midnight) prints `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`. Using the shifted window `[start-39600, end-39600)` in awk gives 48 rows and 2192.90. That is about 86 more, a real gap, but not "far below". The log's total differs again (see Open questions).
5. `logs/report.log:1212` — `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The logged window is the unshifted UTC window even though the offset is known (39600). Line 1214 is `SYD rows=48 total=141236.17`.
6. Red herring: `lib/sum.sh:2-4` has a TODO about rounding. The log has many `WARN  sum     float drift 0.000xxx in partial (rounded at end)` lines, and every drift I saw is below 0.001. That is far too small to explain a large shortfall, so rounding is not the cause.
7. `data/stores.tsv`: `SYD 39600`, `LON 0`, `NYC -18000` (tab-separated, seconds east of UTC). LON is unaffected, which fits "wrong for some stores". NYC should also be wrong, in the opposite direction.
8. `data/sales.tsv` format: `<unix-seconds> <store> <amount>`, with the amount as the third field.

## Hypotheses
- **Proven for the window:** the fix is `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. Local midnight = UTC midnight minus offset, so SYD (+11h) starts 11h earlier. Test: run `sh bin/report.sh SYD 1796256000` and expect about 2192.90 (48 rows). LON should be unchanged. NYC should shift by +5h.
- Sub-cent float drift could still, in theory, change a cent. It is a separate, minor matter. I did not change or test the rounding.

## Open questions
- Why the log shows `total=141236.17` for SYD while the local run gives 2106.81. The log may come from different data or a different run, and I did not resolve it. Line 1215 shows `partial=12696.95 rows=39`, which doesn't match either. Log lines may be noisy or synthetic.
- Whether the reporter's "far below" matches the data here. I only measured about 86 of difference.
- Whether the caller should pass UTC midnight or each store's local date. README and `bin/report.sh:2` say UTC midnight, so keep that interface.

## Where to look first
- `lib/window.sh` (lines 4-8): apply `offset`. This is the only needed change.
- `bin/report.sh:11-12`: consumer of the window. It probably needs no change, though the stderr line could log `tz_offset`.

## Not examined
- Most of `logs/report.log` (139 KB). I only grepped WARN lines and read around line 1212.
- The git history, and DST. Offsets are fixed seconds, so DST isn't modelled.
- Rounding rewrite in `lib/sum.sh`, since the evidence says it isn't the cause.
