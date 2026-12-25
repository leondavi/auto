# Findings

- **Summary:** The cause is a timezone bug, not rounding. `day_window` in `lib/window.sh` looks up the store's UTC offset and then never uses it, so every store's "day" is the UTC day. The fix belongs in that function.

## Observations
1. `lib/window.sh:4` — `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`. The offset is read (SYD=39600, LON=0, NYC=-18000 from `data/stores.tsv`).
2. `lib/window.sh:6-7` — `  start=$2` and `  end=$(( $2 + 86400 ))`. `offset` is never applied, so the window is the UTC midnight to the next UTC midnight.
3. `bin/report.sh:2` says "the day given as its UTC midnight". `README.md:4` says "A store's day runs from its local midnight to the next one". The code does not match the README.
4. `bin/report.sh:12` — `total=$(awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts)`. The filter is correct if the window is correct.
5. Reproduced. I ran `sh bin/report.sh SYD 1796256000` (1796256000 is 2026-12-03 00:00 UTC). It printed `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`.
6. I summed SYD rows by hand with awk over the correct local window. SYD local midnight is UTC midnight minus 39600, so the window is [1796216400, 1796302800). The result was 2192.90 over 48 rows. The report's 2106.81 differs by about 86, so the window is wrong. I did not check how many rows the buggy window holds. The reported "far below" gap may be bigger than what I measured; I don't know what the till shows.
7. `lib/sum.sh:2-4` has `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` and `awk '{ s += $1 } END { printf "%.2f\n", s }'`. This is a red herring. The log line `WARN sum float drift 0.000477 in partial (rounded at end)` (`logs/report.log:13`) shows drift far below a cent.
8. NYC (-18000) is affected the same way, in the other direction. LON (offset 0) is correct by accident.

## Hypotheses
- Fix: in `day_window`, set `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. Sign: local midnight = UTC midnight − offset, for a positive east offset like SYD.
- Test: `sh bin/report.sh SYD 1796256000` should give 2192.90 with start=1796216400, and NYC and LON should be checked the same way. The awk one-liner in observation 6 is the independent check.
- Not proven: that the finance "till" figure equals 2192.90. I only matched my own awk over the same data file.
- Edge case: a fixed offset ignores DST. Sydney is on +11 in December, so 39600 is right for this date. For other dates `stores.tsv` would need DST-aware handling. This is outside the reported bug.

## Open questions
- Is the till figure 2192.90? The data in `data/sales.tsv` is the only source I had.
- Whether any caller passes something other than UTC midnight, such as a local date. I only saw `bin/report.sh`.
- Whether `sales.tsv` timestamps are all UTC epoch seconds. Rows I read are consistent with that.

## Where to look first
- `lib/window.sh:6-7`: the fix.
- `bin/report.sh:9-12`: how the window is consumed. It probably needs no change.
- `data/stores.tsv`: offsets are in seconds.

## Not examined
- `logs/report.log` beyond the first 25 lines and the sum warnings. It is mostly ETL noise. It has no Sydney lines, which I confirmed with grep.
- The git history. There is a single commit.
- `lib/sum.sh` float accuracy beyond the log's drift figure. I think rounding is immaterial here.
