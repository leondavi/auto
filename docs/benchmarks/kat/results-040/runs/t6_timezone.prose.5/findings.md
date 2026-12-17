# Findings: wrong daily sales totals for some stores

## Summary

The bug is a timezone bug, not rounding. `day_window` in `lib/window.sh` computes each store's UTC offset but never applies it, so every store's day window is the UTC day (UTC midnight to the next UTC midnight). For Sydney (offset +39600 s = UTC+11), this drops sales from the first 11 hours of its local day and pulls in sales from the next 11 hours of the following day, so the total is wrong. NYC (offset −18000) is wrong for the same reason. LON (offset 0) is correct by accident. The rounding concern (`lib/sum.sh`) is a red herring: the logged float drift is about 0.0005 per partial, well below a cent.

## Observations

1. **The offset is read but never used.** `lib/window.sh:4-8`:
   - line 4: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - line 6: `  start=$2`
   - line 7: `  end=$(( $2 + 86400 ))`

   `$offset` is assigned on line 4 and then not referenced anywhere. `start` and `end` are computed from the raw UTC midnight `$2` only.

2. **The log confirms the window is the UTC day for SYD.** `logs/report.log:1212`:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   The log prints `tz_offset=39600` but the window still starts at `1796256000`, which is 2026-12-03 00:00 UTC.

3. **The resulting Sydney total for the run.** `logs/report.log:1214`:
   `1796258697 INFO  report  SYD rows=48 total=141236.17`

4. **NYC has the same window.** `logs/report.log:1654`:
   `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`

5. **Where the day boundary should be.** `README.md:4-5` says a store's day "runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds." `data/stores.tsv:1` is `SYD	39600`, `:2` is `LON	0`, `:3` is `NYC	-18000`.
   With `start = utc_midnight - offset`, SYD's Dec 3 window would be `[1796216400, 1796302800)`. The sign convention follows from the README: offset is "from UTC", so a positive offset means local time is ahead of UTC and local midnight is earlier in UTC.
   For NYC, `start = 1796256000 + 18000 = 1796274000`, `end = start + 86400`.

6. **Sum function, for completeness.** `lib/sum.sh:2`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` `lib/sum.sh:4`: `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. The WARN lines in the log (e.g. `logs/report.log:13`, `1796256323 WARN  sum     float drift 0.000477 in partial (rounded at end)`) show drift of order 1e-4 to 1e-3 per partial, which cannot shift a 2-decimal total by a cent in the way that would explain a "far below" gap. The gap in the report is hours of sales, not cents.

7. **The window is applied in the awk filter.** `bin/report.sh:12`: `total=$(awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts)`. The filter is half-open `[a, b)`, which is fine. Only the values of `a` and `b` are wrong.

8. **Data range.** `data/sales.tsv` has 432 rows with timestamps from about 1796083200 (2026-12-01) to 1796342192 (2026-12-04). Rows in the Dec 3 window for SYD should be counted against the corrected window, not the UTC one.

## Hypotheses

- **H1 (main):** Fixing `day_window` to subtract the store's offset from the UTC midnight (`start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`) gives the correct local-day window for each store. Test: run `sh bin/report.sh SYD 1796256000` before and after; the window line should change to `start=1796216400 end=1796302800`, and the total should change. Also check NYC: `sh bin/report.sh NYC 1796256000` should give `start=1796274000 end=1796360400`.
- **H2:** The offset lookup in `lib/window.sh:4` is fine for these three stores, but `offset` should be treated as a shell global or local; it is not currently used, so there is no side effect. Any fix should keep the `: "${offset:=0}"` default for unknown stores, or make an unknown store an error instead of silently using UTC.
- **H3 (not supported):** rounding in `lib/sum.sh` is causing the gap. The drift is tiny and the gap is hours of sales, so this is ruled out as the main cause. The TODO can still be looked at separately.

## Open questions

- Whether the "store's own till" total uses the same convention (local midnight to local midnight) as the README. I assumed it does because the README says so; I did not check any till data, and there is none in the repo.
- Whether `report.sh` is called with a UTC-midnight epoch by the caller (the usage line says "utc midnight epoch"), so the caller does not need to change. I did not check the caller; no script in the repo invokes `report.sh` apart from the header comment.
- Whether the awk filter's `$1 >= a` vs `$1 < b` boundary handling matters for a sale timestamped exactly at a boundary. Unlikely, but not tested.
- Exact expected Sydney total for 2026-12-03. I did not compute it; the next agent can do so with `awk` over `data/sales.tsv` for `$2=="SYD" && $1>=1796216400 && $1<1796302800`.

## Where to look first

1. `lib/window.sh` — the bug. Lines 4-8. The offset is read on line 4 and dropped; lines 6-7 need to subtract it.
2. `bin/report.sh` — lines 9-12 use the output of `day_window` as `start` and `end`. No change expected here, but verify that `set -- $(day_window ...)` still works after the fix.
3. `data/stores.tsv` — the offset data. Sign convention matters; SYD is `39600` (UTC+11) and NYC is `-18000` (UTC-5).
4. `logs/report.log` lines 1212, 1214, 1654 — before/after evidence.

## Not examined

- The `etl` and `report` log lines beyond the ones above. Not needed to locate the bug.
- `.git` history beyond the HEAD commit `09049ff task t6_timezone`. Not checked for prior changes to `window.sh`.
- Whether other callers or tests exist. None were found in the tracked file list (`bin/report.sh`, `lib/window.sh`, `lib/sum.sh`, `data/*.tsv`, `README.md`, `logs/report.log`).
- I did not run `bin/report.sh` myself. The log and code reading were enough to locate the bug, and running it would need `SALES` and a clean environment; the next agent can run it to confirm H1.
