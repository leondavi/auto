# Findings: daily sales report wrong for SYD (and other offset stores)

## Summary

The main bug is a timezone bug, not rounding. `day_window` in `lib/window.sh` reads each store's UTC offset and then never uses it, so every store's day is computed as UTC midnight to UTC midnight. For SYD (offset +39600) that window is 11 hours off from the store's local day. Rounding in `lib/sum.sh` is a real but minor concern (sub-millisecond drift), and is not the cause of a large shortfall.

## Observations

1. **The offset is read but discarded.** `lib/window.sh:4-8`:
   - `lib/window.sh:4` `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `lib/window.sh:5` `  : "${offset:=0}"`
   - `lib/window.sh:6` `  start=$2`
   - `lib/window.sh:7` `  end=$(( $2 + 86400 ))`
   
   `$offset` is never referenced after line 5. `start` is the raw UTC-midnight epoch, so the offset has no effect.

2. **The log confirms the window is UTC-based while reporting a nonzero offset.** `logs/report.log:1212`:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   The start equals 2026-12-03 00:00 UTC (1796256000), even though `tz_offset=39600`. Sydney's local midnight for that day is 1796256000 − 39600 = **1796216400**, so the correct window is [1796216400, 1796302800).

3. **Store offsets.** `data/stores.tsv` (no line numbers needed; the file is 3 lines):
   `SYD	39600`, `LON	0`, `NYC	-18000`.
   Only LON has zero offset, so it is the only store whose window is correct. NYC and SYD are both wrong. The sign convention matters: SYD is UTC+11, so local midnight is *earlier* in UTC than UTC midnight.

4. **Sum/rounding (secondary).** `lib/sum.sh:2` `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` and `lib/sum.sh:4` `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. Summation is in floating point, rounded once at the end. The log's `float drift` WARN lines (e.g. `logs/report.log:13`, `1796256323 WARN  sum     float drift 0.000477 in partial (rounded at end)`) are all below 0.001, so the drift is negligible. This is not the cause of a large shortfall.

5. **Window definition in the README.** `README.md:4-5`: "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds." That confirms the intended behaviour is local-midnight windows, which the code does not implement.

6. **Recomputed totals from the data (my own check, not a repo file).** Using awk over `data/sales.tsv` for SYD:
   - UTC-midnight window [1796256000, 1796342400): 48 rows, total **2106.81**
   - Local-midnight window [1796216400, 1796302800): 48 rows, total **2192.90**
   
   The correct window moves 86.09 in total for SYD on this day.

## Hypotheses

- **H1 (most likely, the bug):** `day_window` should return `start = $2 - offset` (with `offset` read as a number), and `end = start + 86400`. Test: after the fix, `sh bin/report.sh SYD 1796256000` should log `start=1796216400 end=1796302800` and the total should equal the local-window sum (2192.90 by my awk, if the data is as I read it).
- **H2:** The argument's meaning is ambiguous. The arg is called "utc-midnight epoch", which could mean the date's UTC midnight (so subtract the offset) or the store's local date (in which case the window is already a local date and the subtraction is the same). Either way, subtracting offset is the implementation the README describes. Confirm the convention against how `bin/report.sh` is called by the nightly job, if that caller exists in the repo (not found in this tree).
- **H3 (minor):** Switch `sum_amounts` to integer cents (e.g. sum `round($1*100)` then divide) to remove float drift. Low priority; it does not explain the reported gap.

## Open questions

- **The log totals do not match the data file.** `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`, but my awk over `data/sales.tsv` for the same window gives 48 rows and **2106.81**. The row count matches; the total does not, by a factor of about 67. Either the log was produced from a different sales file/version, or the `sum` partials in the log (e.g. `logs/report.log:15` `partial=14747.22 rows=31`) come from other data. I could not reconcile this. The next agent should check which `sales.tsv` the nightly run read (`SALES` env var in `bin/report.sh:8`).
- **The reported direction is "far below", but the log total (141236.17) is far above my data total (2106.81).** The bug report says Sydney is far below the till. I have no till figure in the repo, so I cannot confirm the expected number.
- **Whether `day` is the local date or UTC midnight of the local date** for SYD. See H2.

## Where to look first

1. `lib/window.sh` lines 4–8 — the offset is read at line 4, defaulted at line 5, and ignored by lines 6–7. This is where the fix belongs.
2. `bin/report.sh` lines 7–12 — shows how the window is consumed (`set -- $(day_window ...)`, then `start`/`end` passed to awk as `$1 >= a && $1 < b`). Fix is in `day_window`; the caller needs no change if the returned values are right.
3. `data/stores.tsv` — offset sign convention (SYD +39600 is UTC+11).
4. `logs/report.log:1212` and `:1214` — the bad window and the suspicious total.

## Not examined

- `.git` history beyond HEAD (`73e09a9 task t6_timezone`). I did not check whether a prior version of `window.sh` used the offset.
- The full `logs/report.log` (139 KB). I searched for `SYD`, `window`, `total`, and `WARN` lines and read the lines around the SYD run. I did not scan other stores' totals or the rest of the log for errors.
- `data/sales.tsv` beyond SYD rows and the first 15 lines. I counted 144 SYD rows and did not check for duplicates, timestamp outliers, or malformed amounts (a grep for non-numeric amounts on SYD rows returned none).
- Whether any test harness exists; the file list showed none.
- I did not run `bin/report.sh` itself (I used awk directly on the data), so the window output and total are inferred from the code and my own arithmetic, not from executing the script.
