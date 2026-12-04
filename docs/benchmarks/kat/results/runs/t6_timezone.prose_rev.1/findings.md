# Findings

- **Summary:** The bug is timezone, not rounding. `day_window` reads each store's UTC offset but never applies it, so every store gets the UTC day window. Fix belongs in `lib/window.sh`.

## Observations
- `lib/window.sh:4`: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")` reads the offset (SYD 39600, LON 0, NYC -18000 in `data/stores.tsv`) and defaults it on the next line, then never uses it.
- `lib/window.sh:6-7`: `  start=$2` and `  end=$(( $2 + 86400 ))`. Both are plain UTC midnight and UTC midnight+1 day. The local-midnight window should be `start=$(( $2 - offset ))`, `end=$(( $2 - offset + 86400 ))`. The README says a store's day runs from local midnight, and the local midnight is UTC midnight minus the offset (Sydney, UTC+11, starts its day at 13:00 UTC the previous day).
- `bin/report.sh:9`: `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")` and `bin/report.sh:11`: `echo "window store=$store start=$start end=$end" >&2`. The caller is fine and only consumes start/end. Running `sh bin/report.sh SYD 1796256000` prints `window store=SYD start=1796256000 end=1796342400`. The window is not shifted by 39600.
- `lib/sum.sh:3`: `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. The TODO about rounding is a red herring. Summing floats and rounding once at the end is fine at this scale. The `float drift 0.000xxx` WARNs in the log are about 1e-3 or less, so they can't cause a gap of this size.
- Reproduced with the unshifted window: `SYD 2106.81` (48 rows). With the window shifted by -39600 (done in an ad-hoc awk, no repo change): 2192.90 (48 rows). The row count is the same but the rows are different, so some of a day's sales fall outside the UTC window and others fall in wrongly. LON (offset 0) is unaffected, which fits the report that only some stores are wrong. NYC is shifted the other way (+18000).
- `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The log shows the unshifted window together with the nonzero offset, which confirms the offset is ignored.

## Hypotheses
- Cause: the offset is never applied in `day_window` (high confidence, shown by the code and the repro). Test: after the fix, `sh bin/report.sh SYD 1796256000` should print a window start of 1796216400 and end of 1796302800, and a total of 2192.90.

## Open questions
- `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`. This total is far larger than anything computed from `data/sales.tsv`, which has only 432 rows. The log probably came from a different dataset or a noisy/synthetic log. I did not reconcile it, and I found no way to check the till's own figure.
- Whether sales exactly on a boundary should be treated as `>= start, < end` (the existing convention in `bin/report.sh:12`). This seems right.

## Where to look first
- `lib/window.sh`: subtract `$offset` from both start and end. Keep POSIX `$(( ))` arithmetic. Negative offsets work, since `$2 - (-18000)` is fine.
- Afterwards, check SYD, NYC and LON for 1796256000 and confirm the day totals partition the sales with no overlap across consecutive days.

## Not examined
- Daylight saving. `data/stores.tsv` has fixed offsets, so the README implies it is out of scope.
- The ETL lines in the log (noise), and `data/sales.tsv` content beyond the SYD checks, such as malformed rows.
