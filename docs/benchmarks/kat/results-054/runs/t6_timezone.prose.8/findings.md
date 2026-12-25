# Findings: Sydney daily sales window

## Summary
The report computes every store's day as UTC midnight to UTC midnight. `day_window` reads each store's offset from `data/stores.tsv` into `offset` and then never uses it, so Sydney (offset 39600 = UTC+11) is summed over the wrong 24 hours. This is a timezone bug, not rounding. The fix belongs in `lib/window.sh`. No repository files were changed.

## Observations (most important first)

1. **The offset is read but unused.** `lib/window.sh:4`:
   `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   `lib/window.sh:5`: `  : "${offset:=0}"`
   `lib/window.sh:6`: `  start=$2`
   `lib/window.sh:7`: `  end=$(( $2 + 86400 ))`
   The window is `[$2, $2+86400)`, where `$2` is the UTC midnight passed in. `offset` appears nowhere after line 5.

2. **The README says the window should be local midnight.** `README.md:4`:
   `A store's day runs from its local midnight to the next one; \`data/stores.tsv\` has each`
   and line 5 says the offset is "from UTC in seconds".

3. **Offsets in `data/stores.tsv`:**
   - `data/stores.tsv:1`: `SYD	39600`
   - `data/stores.tsv:2`: `LON	0`
   - `data/stores.tsv:3`: `NYC	-18000`

   Local midnight is `utc_midnight - offset`. For SYD on 2026-12-03 that is `1796256000 - 39600 = 1796216400`, with window end `1796302800`. The code uses `[1796256000, 1796342400)` instead.

4. **The log shows the same unshifted window for every store, including ones with non-zero offsets.** `logs/report.log:1212`:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`
   `logs/report.log:1654`: `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`
   NYC (offset -18000) and SYD (offset 39600) get the same start. The log has a `tz_offset=` field that the current `bin/report.sh:11` does not print, so the log was produced by a different version of the script or the log line was written differently.

5. **Recomputed SYD totals from `data/sales.tsv`** (my own awk runs, not the report script):
   - UTC-midnight window `[1796256000, 1796342400)`: 48 rows, sum 2106.81. This is what the current code computes.
   - Sydney-local window `[1796216400, 1796302800)`: 48 rows, sum 2192.90. This is the correct day.
   - The difference is 86.09. Both windows contain 48 rows, so the bug shows up in the amounts, not the count.
   - First in-window SYD row under the current code: `data/sales.tsv:289` `1796257062	SYD	7.22`.

6. **The log total does not match the sales file.** `logs/report.log:1214` says `total=141236.17`, but the current data gives 2106.81 for the same window and 48 rows. Either the log came from different input, or something else is also wrong. This needs checking before anyone trusts the log's numbers.

7. **Summing and rounding.** `lib/sum.sh:2`:
   `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`
   `lib/sum.sh:4`: `  awk '{ s += $1 } END { printf "%.2f\n", s }'`
   The log's float-drift warnings are tiny, for example `logs/report.log:1200` `WARN  sum     float drift 0.000524 in partial (rounded at end)`, and sub-cent. They cannot explain the Sydney gap, so rounding is a minor issue at most. Floats are still a fragility to keep in mind when the fix is written.

8. **Script flow.** `bin/report.sh:9`: `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`, then `bin/report.sh:12` filters `$1 >= a && $1 < b` on `$start`/`$end` from line 10. The window is fixed in `day_window`, so the fix can stay there.

## Hypotheses
- **H1 (most likely): `day_window` must return `start = utc_midnight - offset` and `end = start + 86400`.** Test: after the change, `sh bin/report.sh SYD 1796256000` should log `start=1796216400 end=1796302800` and total 2192.90. Then check LON (offset 0, unchanged) and NYC (`start=1796274000`, i.e. `1796256000 + 18000`).
- **H2: the log is from an older or different build** that did apply the offset, or the total was computed differently. Unverified. Test by running `sh bin/report.sh SYD 1796256000` and comparing the window line and total to `logs/report.log:1212-1214`.
- **H3: rounding is a secondary issue.** Unlikely to matter at the cent level here. Test by comparing a per-row integer-cents sum with the awk sum.

## Open questions
- Where does the "store's own till" figure come from? I have no till data, so I could not confirm 2192.90 is the correct total. The finance team's number is needed.
- Why does the log total (141236.17) differ so much from the sales file? Checking the `sales.tsv` source or the log's build history would settle it.
- Is `day` always passed as UTC midnight? The README says so, and `bin/report.sh:2` says "the day given as its UTC midnight", but I did not check callers.

## Where to look first
- `lib/window.sh:4-8`: `day_window`. Fix here. `offset` is parsed but ignored, and `end` is hard-coded to `+86400`.
- `bin/report.sh:9-12`: consumes the window. Probably fine as is.
- `data/stores.tsv`: offset source and sign convention (positive = east of UTC).
- `logs/report.log:1212-1214` and `:1654`: evidence the window was not offset.

## Not examined
- **Git history.** `git log` was refused (requires approval), so I could not see when `day_window` changed or whether the `tz_offset` log field was ever printed by the script.
- **Tests.** No test directory exists. I did not run `bin/report.sh` itself because I was told not to change files, and running it writes to the log. I used awk directly on `data/sales.tsv` instead.
- **Other stores' totals.** I only checked SYD in detail. LON (offset 0) should be unaffected, but I did not verify that.
- **The `etl` and `sum` log lines** beyond the sample above, and the rest of the 2403-line log. Searched for SYD and NYC windows only.
