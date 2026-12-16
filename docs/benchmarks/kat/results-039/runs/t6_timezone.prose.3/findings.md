# Findings: Sydney daily total wrong (2026-12-03)

## Summary

The bug is a timezone error, not rounding. `day_window` in `lib/window.sh` reads each store's UTC offset from `data/stores.tsv` but never applies it, so every store's "day" is the UTC day rather than the store's local day. Sydney (offset +39600 s) is shifted 11 hours late, so its window misses its first 11 local hours and picks up the next day's first 11 hours. The fix belongs in `lib/window.sh`, not in `lib/sum.sh`. No repository files were changed.

## Observations

1. **Offset is read but never used** (most important). `lib/window.sh:4`:
   `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   `lib/window.sh:5`:
   `  : "${offset:=0}"`
   `lib/window.sh:6-7`:
   `  start=$2`
   `  end=$(( $2 + 86400 ))`
   The window is `[utc_midnight, utc_midnight + 86400)` for every store. The correct window is `[utc_midnight - offset, utc_midnight - offset + 86400)`. Line 5 is a no-op for the arithmetic, since `offset` is never referenced after line 4.

2. **Data confirms the offset.** `data/stores.tsv` (whole file):
   `SYD	39600`, `LON	0`, `NYC	-18000`.
   Sydney is +11h (DST not modelled, and no DST column exists), so the local midnight for 2026-12-03 is `1796256000 - 39600 = 1796216400` (2026-12-02 13:00 UTC).

3. **Log shows the UTC window is in use.** `logs/report.log:1212`:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   `start=1796256000` is exactly 2026-12-03 00:00 UTC, so the run used the un-offset window even though it printed `tz_offset=39600`. Note that the current `bin/report.sh:11` prints `window store=$store start=$start end=$end` with no `tz_offset` field, so the log line was written by a different version of the script (or the log is from another build). Worth confirming, but it does not change the diagnosis.

4. **Report total for Sydney.** `logs/report.log:1214`:
   `1796258697 INFO  report  SYD rows=48 total=141236.17`
   Recomputing from `data/sales.tsv` with the current data (see 5 and 6) gives a different number, so this total does not reproduce from the present data file (open question below).

5. **Recomputed from current `data/sales.tsv`** (my own awk, no repo edits):
   - Current (buggy) window `[1796256000, 1796342400)`: SYD n=48, sum=2106.81.
   - Correct local-day window `[1796216400, 1796302800)`: SYD n=48, sum=2192.90.
   - Difference: 86.09. Both windows contain 48 SYD rows, so the shift swaps sales in the first 11h for sales in the next day's first 11h.

6. **Rounding is not the cause.** `lib/sum.sh:2` has a TODO:
   `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`
   `lib/sum.sh:4`:
   `  awk '{ s += $1 } END { printf "%.2f\n", s }'`
   The log has many `WARN  sum     float drift 0.000xxx in partial (rounded at end)` lines (e.g. `logs/report.log:13`, `:423`), but every drift is below 0.001. A sub-cent drift cannot produce the gap seen here. Summing with floats is still a latent concern, but it is not the reported bug.

7. **The bug affects every store with nonzero offset, not just SYD.** NYC (`-18000`) is shifted the other way by 5h. The log has `logs/report.log:1654`:
   `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`
   LON (offset 0) is unaffected.

8. **Docs agree with the intended behaviour.** `README.md:3-5` says a store's day "runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds." The code does not do this. `bin/report.sh:2` says the day is "given as its UTC midnight", so the caller's argument is correct and the conversion belongs inside `day_window`.

## Hypotheses

- **H1 (most likely, strong evidence):** `day_window` omits the offset. Fix: in `lib/window.sh`, compute `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`, keeping `offset` defaulting to 0 when the store is missing. Test: `sh bin/report.sh SYD 1796256000` should print a window of `start=1796216400 end=1796302800` and total about `2192.90`. Also check `LON` (offset 0) is unchanged and `NYC` gives `start=1796274000`.
- **H2 (minor, not causal):** float accumulation in `sum_amounts`. Test: sum with `awk` using integer cents (`round($1*100)`) and compare with the current result on the same rows; expected difference is under a cent.
- **Watch for:** `offset` from `awk` will be empty for an unknown store, and the `:=0` default handles that. A store name not in `stores.tsv` will silently use offset 0; worth a note in the fix.

## Open questions

- **Why does the log total (141236.17) not match the data?** The only Sydney total line in the log is `logs/report.log:1214`, and 48 rows of `data/sales.tsv` in the buggy window sum to 2106.81. The log total is about 67x larger. Possible causes: a different `sales.tsv` snapshot when the run happened, the log being from another build, or the etl step (`etl row=... source=pos`) altering amounts. I did not trace the ETL. The next agent should check whether `sales.tsv` has changed since the run (no git history beyond one commit `71f9c34 task t6_timezone`).
- **Does `sales.tsv` have Sydney rows whose amounts have more than two decimals or are in cents?** I checked for amounts over 100 in the window and found none, so amounts look like currency units. Not confirmed for all 432 rows.
- **DST:** `stores.tsv` has a single fixed offset per store. If the finance team expects DST-aware local days (Sydney is +11 in December, +10 in winter), the fixed offset is wrong for other dates. Not an issue for 2026-12-03 under the current data, but out of scope for the reported bug.

## Where to look first

- `lib/window.sh:3-9`: `day_window`. Here is the defect (offset read at line 4, unused). Fix here.
- `bin/report.sh:7-13`: caller. Passes UTC midnight into `day_window`, takes `start`/`end`, runs awk filter `$1 >= a && $1 < b`. Correct as-is once the window is right.
- `data/stores.tsv`: offsets (`SYD 39600`, `LON 0`, `NYC -18000`).
- `logs/report.log:1212` and `:1214`: the Sydney run, its window, and total.
- `README.md:3-5`: the intended definition of a store's day.

## Not examined

- `lib/sum.sh` beyond its three lines: rounding is ruled out as the cause by the drift numbers, so I did not dig further.
- `data/sales.tsv` line by line: I used awk for totals and checked only amount sizes and the store field. I did not verify each ETL-processed row.
- The bulk of `logs/report.log` (2403 lines): I searched it for the window, SYD/NYC/LON totals, WARN lines, and offsets; I did not read it in full.
- Git history: only one commit exists (`71f9c34 task t6_timezone`), so there is no earlier version of `window.sh` to diff against.
- No tests exist in the repo (none found by Glob), and I did not run `bin/report.sh` itself, to avoid producing output or side effects in the work folder. The numbers above come from awk on the data file, not from the script.
