# Findings: daily sales report wrong for non-UTC stores

## Summary

The report's day window is always UTC midnight to UTC midnight plus 86400 s. It ignores each store's offset from `data/stores.tsv`, even though the README says a store's day runs from its local midnight. The offset is read into a variable in `lib/window.sh` and then never used. This shifts the window for SYD (+11h) and NYC (-5h), and LON (offset 0) is unaffected. The rounding in `lib/sum.sh` is a side issue and does not explain a large gap. I did not change any repository file.

## Observations

1. **The offset is read but never used.** `lib/window.sh:4-8`:
   - `lib/window.sh:4`: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `lib/window.sh:5`: `  : "${offset:=0}"`
   - `lib/window.sh:6`: `  start=$2`
   - `lib/window.sh:7`: `  end=$(( $2 + 86400 ))`
   
   `start` and `end` are computed only from the UTC-midnight argument. `$offset` is never referenced after line 5, so the shift is lost.

2. **The README specifies local-midnight windows.** `README.md:4`: `A store's day runs from its local midnight to the next one; \`data/stores.tsv\` has each`. Line 5 says the offsets are "in seconds".

3. **Offsets in the store table.** `data/stores.tsv:1-3`:
   - `SYD	39600`
   - `LON	0`
   - `NYC	-18000`

   These are seconds east of UTC. SYD +11h is correct for December (AEDT). NYC -5h is correct for December (EST). The sign convention is my assumption from these values; the file has no header.

4. **Window lines in the run log do not match the current code.** `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. `logs/report.log:1654`: `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`.
   
   Both show the UTC-midnight window (1796256000 to 1796342400) for SYD and NYC. The log line includes `tz_offset=`, but `bin/report.sh:11` now prints `window store=$store start=$start end=$end` with no `tz_offset`. The run therefore used code different from the current working tree, or the log was written by another version. This is unresolved; see Open questions.

5. **The window is passed straight into the sales filter.** `bin/report.sh:9-10`:
   - `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`
   - `start=$1 end=$2`

   `bin/report.sh:12`: `total=$(awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts)`

   The filter itself is correct for a half-open `[start, end)` window in seconds. The bug is only in the window values.

6. **Rounding happens once, at the end.** `lib/sum.sh:2`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` `lib/sum.sh:4`: `  awk '{ s += $1 } END { printf "%.2f\n", s }'`

   The log has many `WARN  sum     float drift ...` lines (for example `logs/report.log:13`, `logs/report.log:28`). Each reports drift below 0.001. That can flip the last cent in rare half-cent cases, but it cannot account for a gap of tens of dollars. Rounding is not the primary cause.

7. **Recomputed totals from `data/sales.tsv` (awk, my calculation).** The epoch for 2026-12-03 UTC midnight is 1796256000; I checked it by hand (1767225600 for 2026-01-01 plus 336 days).

   | Store | Window used | Rows | Total |
   |---|---|---|---|
   | SYD | current: 1796256000 to 1796342400 (UTC midnight) | 48 | 2106.81 |
   | SYD | corrected: 1796216400 to 1796302800 (local midnight, offset -39600) | 48 | 2192.90 |
   | NYC | current: 1796256000 to 1796342400 (UTC midnight) | 48 | 2725.90 |
   | NYC | corrected: 1796274000 to 1796360400 (local midnight, offset +18000) | 38 | 2225.52 |

   The `data/sales.tsv` has 144 SYD rows overall. Only the windows above were summed.

## Hypotheses

- **H1 (primary, high confidence): the window ignores the offset.** Fix `day_window` in `lib/window.sh` so it shifts by the store's offset: `start = utc_midnight - offset` and `end = start + 86400`. With the offset convention above (seconds east of UTC), SYD becomes 1796216400 to 1796302800 and NYC becomes 1796274000 to 1796360400. The `: "${offset:=0}"` line suggests the intended default for an unknown store is 0.
  - **Test:** run `sh bin/report.sh SYD 1796256000` and check the window in stderr. Sum `data/sales.tsv` rows for SYD in `[1796216400, 1796302800)` by an independent method and compare with the output.
  - **Expected:** SYD 2192.90 under the corrected window, versus 2106.81 now.
- **H2 (minor, low confidence): cent-level rounding.** Test by summing with per-row integer cents, then comparing with the float result for each store-day. This would at most move totals by one cent.

## Open questions

- **The "till" figure is not in the repo.** I have no reference value for Sydney's till total, so I cannot confirm that the corrected window matches the store's own till. The gap the report describes ("far below") is not obviously reproduced by 2106.81 vs 2192.90, which is an 86-unit difference. Either the till figure is in another system, or the data contains something else (for example, sales with bad timestamps or duplicated rows). Check the till value directly.
- **Which code produced `logs/report.log`?** The `window` lines carry `tz_offset=` (lines 1212 and 1654), but the current `bin/report.sh:11` does not print it. Check `git log -p` for `bin/report.sh` and `lib/window.sh`. The repo has one commit (`3b8f60c task t6_timezone`), so history may not show it.
- **Sign convention.** Not documented. I assumed seconds east of UTC (SYD +39600). If the convention were reversed, SYD and NYC would both be wrong in the opposite direction; this needs confirming against the README or finance.
- **Does the `window` log line come from a patch that was reverted?** The log shows `tz_offset=` but the code does not, so an earlier fix may have been lost. Compare the log's expected behaviour with the code.
- **Are there sales near the day boundaries?** I did not check whether timestamps in `data/sales.tsv` fall in the hours that change between the current and corrected windows.

## Where to look first

1. `lib/window.sh:3-9`. This is where the offset is read and dropped. Apply the shift here.
2. `bin/report.sh:9-12`. The caller. It passes the window straight to the sales filter. Probably no change is needed here.
3. `data/stores.tsv:1-3`. Offset values and their sign convention.
4. `README.md:4-5`. The spec: local midnight to local midnight.
5. `logs/report.log:1212` and `logs/report.log:1654`. Evidence that the run used UTC-midnight windows; the `tz_offset=` field suggests a different code version.
6. `lib/sum.sh:2-4`. Rounding. Lower priority; the TODO is for finance.

## Not examined

- **Most of `logs/report.log`.** The file has 2404 lines and I read 742 (lines 1-742). I searched it for `window` lines (found lines 1212 and 1654) and read the sum and drift warnings in the first part. I did not read the rest. This could hide other `report` lines, such as errors or other window values.
- **Git history.** I did not run `git log` or `git diff`. The repo has one commit; any earlier version of `bin/report.sh` or `lib/window.sh` is unexamined.
- **The `etl` lines in the log.** These are routine `ok` entries and appear unrelated to the window calculation.
- **Full `data/sales.tsv`.** I summed only the SYD and NYC rows in the two windows. I did not check for duplicate rows, malformed lines, or timestamps outside the expected range.
- **Tests.** The repo has no test directory that I found.
