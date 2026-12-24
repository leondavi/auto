# Findings

**Summary:** The cause is a timezone bug, not rounding. `day_window` reads each store's UTC offset but never applies it, so every store's "day" is the UTC day. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` — `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")` reads the offset (SYD=39600, LON=0, NYC=-18000 per `data/stores.tsv:1-3`).
2. `lib/window.sh:6-7` — `  start=$2` and `  end=$(( $2 + 86400 ))`. `offset` is never used, so the window is the UTC day. The README (`README.md:4`) says "A store's day runs from its local midnight to the next one".
3. `bin/report.sh:12` — `total=$(awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts)`. The filter is correct as written; it just receives the wrong window.
4. `logs/report.log:1212` — `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The start is the UTC midnight (1796256000 = 2026-12-03 00:00 UTC) even though tz_offset=39600 was known. NYC at line 1654 shows the same pattern with offset -18000.
5. `lib/sum.sh:2` — `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is a red herring. The log WARN "float drift 0.000477" is far too small to explain the gap.
6. I ran `sh bin/report.sh SYD 1796256000`, which is read-only. It printed `SYD 2106.81` with the UTC window `start=1796256000 end=1796342400`. The log's line 1214 `SYD rows=48 total=141236.17` is the log's own run and differs from this. I did not reconcile the two.

## Hypotheses
- The correct window is `start = day - offset`, `end = start + 86400`. Local midnight is UTC midnight minus the offset, so SYD (+11h) starts at 1796256000-39600 = 1796216400. NYC (-5h) starts at day+18000. LON is unchanged.
- To test: run `sh bin/report.sh SYD 1796256000` after the fix. The window should be start=1796216400 end=1796302800, and the total should include the SYD sales from the first 11 hours that were missed. Then check LON (unchanged) and NYC (shifted).

## Open questions
- Why the log total (141236.17, 48 rows) differs from the current data's total. The log may come from a different `sales.tsv`, or may include noise. I did not investigate.
- Whether `data/sales.tsv` covers the days before 2026-12-03 (needed for SYD's early hours). Check the min timestamp.
- DST: offsets are fixed seconds in `stores.tsv`, so DST is not handled. Probably out of scope. Sydney is on DST in December (+11h), which matches the file.

## Where to look first
- `lib/window.sh:6-7` — apply `offset` here.
- `data/sales.tsv` — confirm it contains rows for the shifted windows.

## Not examined
- Rounding in `lib/sum.sh`. It looks fine and the drift is negligible.
- The bulk of `logs/report.log`. It is mostly etl/debug noise; I only grepped for window/SYD/ERROR.
- The git history.
