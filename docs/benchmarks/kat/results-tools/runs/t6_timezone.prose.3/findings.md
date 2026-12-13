# Findings: wrong daily totals for some stores

## Summary

The bug is in the day window, not in rounding. `day_window` in `lib/window.sh` reads each store's UTC offset and then never uses it, so every store's "day" is the UTC day. Only stores with a non-zero offset (SYD +39600, NYC -18000) are affected; LON (offset 0) is correct. The fix belongs in `lib/window.sh`. Nothing in the repo has been changed.

## Observations

Most important first.

1. **The offset is read but never applied.** `lib/window.sh:4-7`:
   - `lib/window.sh:4`: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `lib/window.sh:5`: `  : "${offset:=0}"`
   - `lib/window.sh:6`: `  start=$2`
   - `lib/window.sh:7`: `  end=$(( $2 + 86400 ))`

   `start` is the UTC midnight passed in, and `end` is that plus 86400. `offset` is never referenced after line 5. The `:=0` default also means an unknown store name is silently treated as UTC, with no error.

2. **The README says local midnight, and the code does not do that.** `README.md:4`: `A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds.`

3. **Offsets are in `data/stores.tsv`.** Full file:
   - `SYD	39600`
   - `LON	0`
   - `NYC	-18000`

   Sign convention is not documented. The reading that matches reality for December is seconds east of UTC: SYD +39600 is UTC+11 (AEDT), and NYC -18000 is UTC-5 (EST). This is my inference, not something the repo states.

4. **The run log confirms the window is UTC for SYD.** `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. Here `start=1796256000` is the UTC midnight of the day, and `end` is `start + 86400`. The `tz_offset=39600` is logged but not applied. The total is on `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`. NYC does the same at `logs/report.log:1654`: `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`.

   Note: the log's window line has a `tz_offset=` field, but the current `bin/report.sh:11` prints only `store`, `start`, and `end`. So the log came from a different version of the script, or the script was edited after that run. See Open questions.

5. **The caller passes the UTC midnight.** `bin/report.sh:7-10`:
   - `bin/report.sh:7`: `store=${1:?store} day=${2:?utc midnight epoch}`
   - `bin/report.sh:9`: `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`
   - `bin/report.sh:10`: `start=$1 end=$2`

   The total is computed on `bin/report.sh:12` as `$1 >= a && $1 < b`, so the window bounds decide which sales are included. No local-time adjustment exists anywhere else.

6. **Rounding is a red herring for the "far below" symptom.** `lib/sum.sh:2`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` `lib/sum.sh:4`: `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. The log's drift warnings are all sub-cent, for example `logs/report.log:235`: `1796257757 WARN  sum     float drift 0.000959 in partial (rounded at end)`. Float drift can move a total by at most a cent or two; it cannot explain a large gap.

7. **Sales data.** `data/sales.tsv` rows are `<unix-seconds> <store> <amount>`. Sample from the first 30 lines: `1796084774	SYD	52.38`, `1796085762	SYD	24.88`, `1796087448	SYD	8.17`, all amounts 6 to 90. A grep found no amount with a decimal part of 3 or more digits, and no amount with 4 or more integer digits. `data/sales.tsv` has 144 SYD rows in total.

## Hypotheses

**H1 (main, strongly supported):** `day_window` ignores the offset, so SYD and NYC are summed over the wrong interval.

With the correct convention, local midnight in UTC is `day - offset`:
- SYD (offset 39600): correct window is `[1796216400, 1796302800)`. Current window is `[1796256000, 1796342400)`. That is 11 hours shifted. The current code includes 11 hours of sales that belong to the next local day and drops 11 hours that belong to this one.
- NYC (offset -18000): correct window is `[1796274000, 1796360400)`. Current window is `[1796256000, 1796342400)`.
- LON (offset 0): both are identical, which matches the report that LON is fine.

Test:
1. Sum SYD rows from `data/sales.tsv` where the timestamp is in `[1796216400, 1796302800)`, and compare with the current total (141236.17 per the log).
2. After the fix, run `sh bin/report.sh SYD 1796256000` and check that the stderr window line shows `start=1796216400 end=1796302800`.
3. Check that LON's output is unchanged.

Fix shape, for the next agent to decide: `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`, with `offset` defaulting to 0 only if that is intended. Consider failing loudly on an unknown store instead of using `:=0`.

**H2 (secondary, minor):** `sum_amounts` adds floats and rounds once, so totals can be off by a cent. Test: sum in integer cents (for example `round($1*100)`) and compare with the float sum for the same rows. This is a cleanup, not the cause of the reported gap.

## Open questions

1. **The log's totals cannot be reproduced from the current data.** SYD shows `rows=48 total=141236.17`, which is about 2942 per row. Every amount I saw in `data/sales.tsv` is in the range 6 to 90, so 48 rows of this data would sum to a few thousand at most. The `partial=` lines in the log show the same pattern (for example `logs/report.log:350`: `partial=879.99 rows=19`, `logs/report.log:351`: `partial=16192.96 rows=24`). Either the log came from a different sales file, or the amounts in some rows are much larger than the sample. Next step: check whether `data/sales.tsv` contains any amount above 100, using a full-file search rather than the sample.
2. **The log's window line differs from the current script.** The log has `tz_offset=` but `bin/report.sh:11` does not print it. Check `git log -p -- lib/window.sh bin/report.sh` to see whether an earlier version applied the offset and a later commit removed it. That would show whether this is a regression, which matters for the fix.
3. **What "far below" means for the expected value.** I do not have the till figure for Sydney. The fix is correct by construction, but the size of the gap only comes from the till total.
4. **Sign convention.** Assumed "seconds east of UTC". If the offsets were meant the other way, the correct SYD window would shift in the opposite direction. Confirm with the owner of `stores.tsv`, or with the till total.
5. **Fixed offsets.** `data/stores.tsv` has one fixed offset per store, so any date inside a DST change would be wrong. 2026-12-03 is not in a DST change for SYD (AEDT, +11) or NYC (EST, -5), so this does not affect the reported day.

## Where to look first

1. `lib/window.sh`: the whole file is 9 lines. The bug is in lines 4 to 7. This is where the fix belongs.
2. `bin/report.sh`: lines 9 to 12 show how the window is used. Only the window bounds need to change; the awk filter on line 12 is correct.
3. `README.md` and `data/stores.tsv`: the documented contract and the offset values. Use them to confirm the sign convention.
4. `logs/report.log`: lines 1212 and 1654 are the window lines for SYD and NYC. Use them to confirm the before state.

## Not examined

- **Full `logs/report.log`.** I read lines 1 to 742 (of 2404) and used grep for `SYD`, `window`, `report` and error words. I did not read the rest of the log in full, so I may have missed other error lines or later runs.
- **Git history.** I did not run `git log` or read any commit objects. Open question 2 needs this.
- **All of `data/sales.tsv`.** I read the first 30 rows and used grep to count patterns. I did not sum any store's rows by hand or compare against a till figure.
- **`lib/sum.sh` rounding behaviour on negative or very large values.** Only the sub-cent drift in the log was examined.
- **Nothing was run.** I did not execute `bin/report.sh`, so the claims about current output are from reading the code and the log, not from a run.
