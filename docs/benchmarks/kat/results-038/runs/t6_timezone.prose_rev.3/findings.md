# Findings

**Summary:** The cause is a timezone bug, not rounding. `day_window` reads each store's UTC offset and never uses it, so every store gets the UTC day instead of its local day. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` — `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The offset is read (SYD=39600).
2. `lib/window.sh:6-7` — `  start=$2` and `  end=$(( $2 + 86400 ))`. The offset is never applied, so the window is the UTC day. README says a store's day runs from local midnight to the next one (`README.md:4`).
3. `bin/report.sh:9` — `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`. The caller passes the UTC midnight and trusts the window it gets back. `bin/report.sh:12` filters `$1 >= a && $1 < b` correctly, so it needs no change.
4. `data/stores.tsv:1-3` — `SYD	39600`, `LON	0`, `NYC	-18000`. The offset is seconds east of UTC. Local midnight in UTC is therefore `day - offset`.
5. `logs/report.log:1212` — `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The window is the plain UTC day even though the offset is 39600.
6. I ran `sh bin/report.sh SYD 1796256000` (2026-12-03 UTC midnight). It printed `SYD 2106.81` with the window 1796256000–1796342400.
7. With the corrected window `[1796256000-39600, +86400) = [1796216400, 1796302800)`, a plain awk sum over data/sales.tsv gives 2192.90. Both windows contain 48 SYD rows. These numbers are small differences, not "far below". See open questions.
8. `lib/sum.sh:2` — `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` and `lib/sum.sh:4` — `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. This is the rounding suspicion. The log has `logs/report.log:13` — `WARN  sum     float drift 0.000477 in partial (rounded at end)`. A drift of 0.0005 is far too small to matter, so it is a red herring.
9. LON (offset 0) is unaffected, which fits the offset-ignored cause. NYC (-18000) is also wrong. The window for NYC is logged at `logs/report.log:1654`.

## Hypotheses
- Proven in outline: `day_window` should compute `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. To test, run `sh bin/report.sh SYD 1796256000` after the fix and expect about 2192.90. Check that LON is unchanged and that NYC shifts by +18000 s.
- Float rounding is very unlikely to matter. Optionally confirm by summing in integer cents.

## Open questions
- The log says `logs/report.log:1214` — `SYD rows=48 total=141236.17`. This is not 2106.81 or 2192.90, even though the row count is 48. `logs/report.log:1215` — `DEBUG sum     partial=12696.95 rows=39` suggests the log's numbers do not come from data/sales.tsv as it stands now. I did not find where the log comes from. Treat the log totals as unreliable and check against `bin/report.sh` output.
- The report says "far below what the till shows". The corrected figure (2192.90) is only about 4% above the current one (2106.81). The data may not reproduce the full gap.
- No file here shows how callers choose the `day` argument (UTC midnight of the store's local date). Is it always a UTC midnight? The README says so.
- DST: offsets are fixed numbers, so there is no DST handling. Sydney is on daylight time in December, and 39600 matches that. In other months the fixed value would be wrong. This is probably out of scope.

## Where to look first
- `lib/window.sh` — the fix goes here (apply `offset` to start and end).
- `bin/report.sh:9-12` — confirm the contract (the day is UTC midnight) and that no second offset is applied.

## Not examined
- `logs/report.log` (139 KB) beyond about 20 lines and a keyword search. It is large and mostly etl noise.
- Git history (a single commit).
- Whether the sales data crosses day boundaries for edge cases (rows exactly on a boundary).
