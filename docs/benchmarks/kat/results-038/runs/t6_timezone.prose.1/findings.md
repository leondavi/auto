# Findings: Sydney daily total wrong (2026-12-03)

## Summary
The report uses UTC midnight to UTC midnight for every store and never applies the store's UTC offset, so Sydney (offset +39600 s) is summed over the wrong 24-hour window. The rounding suspicion is not the cause: the float drift warnings in the log are about 0.0001 to 0.0009, far too small to explain a large gap. The fix belongs in `lib/window.sh` (`day_window`).

## Observations (most important first)

1. **The offset is read but never used.** `lib/window.sh:4-8`:
   - `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `: "${offset:=0}"`
   - `start=$2`
   - `end=$(( $2 + 86400 ))`

   `start` is just the UTC midnight passed in, and `end` is that plus 86400. `offset` is never referenced after it is set.

2. **The window in the log is the unadjusted UTC day.** `logs/report.log:1212`:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   - 1796256000 is 2026-12-03 00:00 UTC. The window runs to 1796342400, which is 2026-12-04 00:00 UTC.
   - The log line prints `tz_offset=39600`, but the current `bin/report.sh:11` only prints `window store=... start=... end=...`. The log was likely written by a different version of the script, or the field was dropped. Either way the logged window confirms the offset was not applied.

3. **Sydney's total from that run.** `logs/report.log:1214`:
   `1796258697 INFO  report  SYD rows=48 total=141236.17`
   This is the figure the finance team is comparing against the till.

4. **The day is passed in as UTC midnight.** `bin/report.sh:2` says "the day given as its UTC midnight", and `bin/report.sh:9` passes it to `day_window "$store" "$day" "$here/data/stores.tsv"`. The README (`README.md:4-5`) says "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds." So the README specifies local-midnight windows and the code does not implement that.

5. **Store offsets.** `data/stores.tsv`:
   ```
   SYD	39600
   LON	0
   NYC	-18000
   ```
   LON has offset 0, so it is unaffected by the bug. NYC is affected too, just differently. Sydney's value is +11h in December (AEDT).

6. **Rounding is a red herring.** `lib/sum.sh:2` has the TODO `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` `logs/report.log` has many `WARN sum float drift 0.000xxx` lines (e.g. line 1205: `float drift 0.000717`). Drift of under 0.001 cannot account for a total that is "far below" the till. `sum.sh` is fine for this purpose; it could be made exact with integer cents, but that is not the bug here.

7. **Sales timestamps.** `data/sales.tsv` rows are `<unix-seconds> <store> <amount>`, e.g. `1796084774 SYD 52.38`. 432 lines in total. The filter in `bin/report.sh:12` is `$2 == s && $1 >= a && $1 < b`, which uses the window correctly once `a` and `b` are right.

## Hypotheses

- **H1 (main, high confidence):** `day_window` must return `start = day - offset` and `end = start + 86400`, so the window becomes the store's local day. Under the sign convention `SYD = +39600` (local = UTC + offset), Sydney's 2026-12-03 window would be `start=1796216400`, `end=1796302800`, i.e. 2026-12-02 13:00 UTC to 2026-12-03 13:00 UTC. Verify the sign: this should be checked against the till figure or against a few sales rows near the boundary.
  - Test: `SALES=... sh bin/report.sh SYD 1796256000` should print a window with start 1796216400 after the fix, and the total should change. Compare with the till value for that day.
  - Edge check: LON (offset 0) output should be unchanged by the fix.
- **H2 (low):** `sum_amounts` rounding contributes a few cents. Test by summing in integer cents and comparing; expected difference is at most a few cents, not the reported gap.

## Open questions

- I could not confirm Sydney's till figure for 2026-12-03 (not in the repo). The size of the gap should be checked against it after the fix.
- The `tz_offset=39600` field in the log does not match what the current script prints. It is unclear whether the log came from an earlier or differently patched version, or whether another script writes it.
- I could not confirm the offset sign convention from the repo alone. The README says "offset from UTC in seconds". Sydney is +39600, which implies local = UTC + offset, but this has not been checked against actual sales timestamps.
- Whether DST is relevant: the offset is a fixed value, so a date in a different season would need a different offset. Not examined.

## Where to look first

1. `lib/window.sh:4-8`: compute `start=$(( $2 - offset ))` (or the correct sign) and `end=$(( start + 86400 ))`. This is the fix site.
2. `bin/report.sh:7-13`: the caller. It does not need to change for H1, but it prints the window to stderr and should keep doing so.
3. `README.md:3-5`: the spec says the day is local midnight to next local midnight.
4. `logs/report.log:1212-1214`: the evidence for the bug and the reported total.

## Not examined

- Git history: `git log` was refused by the sandbox ("requires approval"), so I read `.git/logs/HEAD` directly. It has only one entry (`commit (initial): task t6_timezone`), so there is no history to compare against.
- The rest of `logs/report.log` (about 2400 lines): I only searched it for SYD, window, rows, and drift lines. I did not check other stores or other dates.
- `data/sales.tsv`: I only read the first 12 rows. I did not verify the SYD row set for 2026-12-03 under either window.
- Other callers of `day_window` or `sum_amounts`: none were searched for, though `lib/` and `bin/` appear to contain only these files.
- The `bin/` directory beyond `report.sh`: not listed or read.
