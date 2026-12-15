# Findings: Sydney daily sales report

## Summary
The report uses the UTC day as each store's day and ignores `data/stores.tsv` offsets. In `lib/window.sh`, `day_window` reads the SYD offset (39600 s, UTC+11) into `offset` but never applies it to `start` or `end`, so SYD's window is the UTC day, not Sydney's local day. Rounding is not the cause: the float drift in the log is about 1e-4 or less.

## Observations (most important first)

1. **The offset is read but never used.** `lib/window.sh:4-8`:
   - `4:  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `5:  : "${offset:=0}"`
   - `6:  start=$2`
   - `7:  end=$(( $2 + 86400 ))`

   `start` should be `$2 - offset` and `end` should be `$2 - offset + 86400`. `offset` is set on line 4 and not referenced again.

2. **The README states the intended behaviour.** `README.md:4` says: "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds."

3. **Store offsets.** `data/stores.tsv:1` is `SYD	39600` (UTC+11). `data/stores.tsv:3` is `NYC	-18000`. `data/stores.tsv:2` is `LON	0`, so LON is unaffected by the bug, which fits the report only failing "for some stores".

4. **The log shows the uncorrected window for SYD.** `logs/report.log:1212`:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`

   `start=1796256000` is 2026-12-03T00:00:00Z (UTC midnight). With `tz_offset=39600`, the correct start is 1796256000 - 39600 = 1796216400. The log line also prints `tz_offset`, which the current `lib/window.sh` never does, so this log is probably from an earlier or different version of the script.

5. **SYD total in the log.** `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`. This does not match the data (see Hypotheses), so the log may come from a different sales input.

6. **Rounding is probably not the cause.** `lib/sum.sh:2` has the TODO "check rounding; awk adds floats and %.2f rounds once at the end". The warnings are like `logs/report.log:13: WARN  sum     float drift 0.000477 in partial (rounded at end)`. Drift is around 1e-4, far too small to explain a large gap.

7. **Window-selection code in `bin/report.sh`.** `bin/report.sh:9` calls `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`. `bin/report.sh:12` filters with `$1 >= a && $1 < b` on the awk `[start,end)` range. The filter itself is fine; the bad input is the window.

## Hypotheses
- **H1 (most likely, the bug):** the missing offset in `lib/window.sh` puts SYD's sales from roughly 11:00 to 24:00 local time into the next local day and drops the first 11 hours of the local day. Fix: apply `offset` to `start` and `end` in `day_window`, using the sign convention in `stores.tsv` (local midnight = UTC midnight - offset).
- **H1 test:** run `sh bin/report.sh SYD 1796256000` with and without the fix. Expected corrected window: start=1796216400 end=1796302800.
- **H1 numbers (from `data/sales.tsv`, computed by awk):**
  - Current window [1796256000, 1796342400): SYD rows=48, total=2106.81.
  - Corrected window [1796216400, 1796302800): SYD rows=48, total=2192.90.
  - The difference is 86.09, and the row count is the same, so this window shift alone does not account for a "far below" gap. It needs checking against the till figure.
- **H2 (less likely):** rounding. Ruled out as the main cause by the tiny drift values above, but `sum.sh` could still be wrong if amounts carry more than two decimals. Not checked.

## Open questions
- Why does `logs/report.log` show SYD total=141236.17 when `data/sales.tsv` gives 2106.81 (current window) or 2192.90 (corrected)? The log may come from a different sales file, a different day, or a different version of the script. Check the `SALES` environment variable and the log's source before trusting either number.
- What total does the Sydney till show for 2026-12-03? Not in the repo, so I could not compare.
- Does `data/sales.tsv` have timestamps that are not in order, duplicates, or other-store rows that would affect the total? Not checked.
- Is the offset sign convention in `stores.tsv` as the README describes (positive = ahead of UTC)? Assumed, not verified against a till figure.

## Where to look first
- `lib/window.sh` lines 4-8: this is where the offset is dropped. Start here.
- `README.md` line 4: the intended local-day definition.
- `data/stores.tsv`: offset values.
- `bin/report.sh` lines 9-12: consumes the window.
- `logs/report.log` lines 1212 and 1214: the SYD window and total as logged.

## Not examined
- `.git` history: I did not run `git log` or `git diff` to see when `window.sh` changed. That could show whether the offset line was removed, which would confirm the regression.
- Sales timestamp distribution and duplicate rows in `data/sales.tsv`: not checked beyond the SYD count.
- Other stores' log totals and NYC behaviour: only the SYD window was checked closely. NYC is expected to be wrong in the same way (offset -18000).
- No files in the repository were modified. The only file created is this one.
