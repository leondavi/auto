# Findings

- **Summary:** The cause is a timezone bug, not rounding. `day_window` reads each store's UTC offset and then ignores it, so every store gets the UTC day. Sydney (+11h) is the most affected. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` — `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")` reads the offset (SYD = 39600).
2. `lib/window.sh:6-7` — `  start=$2` and `  end=$(( $2 + 86400 ))`. The offset is never used, so the window is the UTC day, not the store's local day.
3. `data/stores.tsv:1-3` — `SYD	39600`, `LON	0`, `NYC	-18000`. LON is unaffected because its offset is 0. NYC is affected in the other direction.
4. `README.md:4` says a store's day runs from its local midnight to the next one. The code does not do this.
5. `bin/report.sh:12` — `awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts`. The filter is correct as long as the window is correct.
6. `logs/report.log:1212` — `window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The window start is the UTC midnight, even though the log shows the offset was known. The log's `report.sh` line was not found in the repo's script, so the log may come from a different build.
7. Reproduction (I ran these):
   - `sh bin/report.sh SYD 1796256000` prints `SYD 2106.81` with the current code.
   - `sh bin/report.sh SYD 1796216400` prints `SYD 2192.90`. 1796216400 is the UTC midnight minus 39600, which is the correct local midnight, so this is the expected fix. The window then covers 1796216400 to 1796302800.
   - The two totals differ, which confirms the window is the problem.
8. `lib/sum.sh:2-4` — the TODO says "check rounding", and the code is `awk '{ s += $1 } END { printf "%.2f\n", s }'`. It sums floats and rounds once at the end. `logs/report.log:1209` has `WARN sum float drift 0.000869 in partial (rounded at end)`. The drift is under a thousandth of a cent, so it is far too small to explain a large shortfall. It is a red herring.

## Hypotheses
- Fix: in `day_window`, use `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. The local midnight in UTC is the UTC midnight minus the offset.
- To test, run `sh bin/report.sh SYD 1796256000` after the fix and compare it with 2192.90. Also run NYC (offset -18000, so the window shifts forward) and check that LON does not change.
- The `: "${offset:=0}"` default handles an unknown store silently. It may be worth a warning, but that is optional.
- DST is not an issue, because the offsets are fixed numbers. The 2026-12-03 window has no transition for SYD, since the offset is already 39600.

## Open questions
- The log reports `rows=48 total=141236.17` for SYD, but my local run gives about 2106.81. The local `data/sales.tsv` may be a different or smaller sample than last night's production data, so the log's total can't be reproduced here.
- Is the "day" argument always a UTC midnight? `report.sh:2` says so, and the fix assumes it.
- Is the finance team's till figure for the local day 2026-12-03? I assumed so.

## Where to look first
- `lib/window.sh`, lines 4-8. This is where the fix goes.
- `bin/report.sh:9-11`, to confirm how the window is consumed. It probably needs no change.

## Not examined
- `lib/sum.sh` rounding beyond the observation above. The drift is tiny, so I didn't pursue it.
- The full `logs/report.log` (139 KB). I only read lines around the SYD entries.
- `data/sales.tsv` row by row, including rows that cross midnight boundaries or malformed lines.
- The git history, which has a single commit.
