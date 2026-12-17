# Findings: Sydney daily total wrong (2026-12-03)

## Summary

The window calculation ignores the store's timezone offset, so each store's day is computed as UTC midnight to UTC midnight rather than local midnight to local midnight. For SYD (offset +39600 s = UTC+11) the window is shifted 11 hours late. This is the likely cause of the wrong total, not rounding. Rounding (float sums printed with `%.2f`) is a real but secondary issue that only moves totals by about a cent.

## Observations

1. **`lib/window.sh:4-8`**: the offset is read, defaulted, and then never used.
   - `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `  : "${offset:=0}"`
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`
   
   `start` and `end` are the raw UTC-midnight argument and +86400, with no `- offset`.

2. **`logs/report.log:1212`** confirms the window used for SYD:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   The log prints `tz_offset=39600` next to a window that starts at the bare UTC midnight (1796256000). The offset was looked up but did not affect the window.

3. **`logs/report.log:1214`**: `1796258697 INFO  report  SYD rows=48 total=141236.17`. This is the wrong total from last night's run for SYD.

4. **`logs/report.log:1654`**: `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`. NYC (offset -18000) gets the identical, unshifted window, so NYC is also wrong, just in the other direction. The bug affects every non-zero-offset store; LON (offset 0) is correct by coincidence.

5. **`bin/report.sh:9-10`**: `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")` then `start=$1 end=$2`. The window is passed through unchanged.

6. **`bin/report.sh:12`**: the query is `'$2 == s && $1 >= a && $1 < b { print $3 }'`. The comparison logic is fine; it only depends on `a`/`b`.

7. **`lib/sum.sh:2-4`**: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` and `awk '{ s += $1 } END { printf "%.2f\n", s }'`. Summation is done in binary floats.

8. **`logs/report.log`** has many `WARN  sum     float drift 0.000xxx in partial (rounded at end)` lines (e.g. line 13: `float drift 0.000477`). Drift is under a millicent per partial, so it cannot explain a "far below" total.

9. **`README.md:4-5`**: `A store's day runs from its local midnight to the next one; data/stores.tsv has each store's offset from UTC in seconds.` The README states the intended behaviour, which the code does not implement.

10. **`data/stores.tsv`**: `SYD	39600`, `LON	0`, `NYC	-18000`.

## Hypotheses

- **H1 (main):** The fix belongs in `lib/window.sh`. The local-midnight UTC epoch is `start = utc_midnight - offset` and `end = start + 86400`. Test: with `SYD` and the arg `1796256000`, the window should become `start=1796216400 end=1796302800`. Confirm by running `sh bin/report.sh SYD 1796256000` and checking that the stderr `window` line and the total change. Sign convention: the offset is "UTC + offset = local", so local midnight in UTC is `midnight_utc - offset`. Verify the sign against the README/the till figure before committing; the next agent should check that NYC (-18000) moves *later*, not earlier.
- **H2 (secondary, not the reported bug):** `sum_amounts` should sum in integer cents (or use awk with rounding per row) to remove float drift. Expected effect: at most about 0.01 per store-day; it will not account for the reported gap.
- **H3 (open):** the caller's argument convention. The script header says the day is "given as its UTC midnight", but the README says "A store's day runs from its local midnight". If the caller passes a *local* date's epoch in some cases, subtracting the offset would double-shift. Check how `bin/report.sh` is called (last night's run passed `1796256000`, which is UTC midnight per the log).

## Open questions

- Sample rows in `data/sales.tsv` (first 60 lines, timestamps ~1796083000–1796118000) fall *before* the window in the log (1796256000). I did not check whether `sales.tsv` contains rows in the 2026-12-03 window for SYD. Count the SYD rows in `[1796216400, 1796302800)` vs `[1796256000, 1796342400)` to confirm the expected correct total and that the shift explains the difference.
- Whether the till's figure corresponds to local midnight (the README's definition). Assumed yes, not verified.
- Whether `logs/report.log` line 1214's `total=141236.17` is for the full day or a partial run.

## Where to look first

1. `lib/window.sh` lines 4-8: the unused `offset` and the missing `- offset` in `start`.
2. `bin/report.sh` lines 9-12: how the window is consumed; no change expected here.
3. `logs/report.log` lines 1212 and 1214: the evidence for SYD.
4. `README.md` lines 3-5: the documented intended semantics.

## Not examined

- `git log` for `lib/window.sh` and `bin/report.sh`: the Bash call was refused (requires approval), so I could not see the commit history or whether the offset logic was ever present or removed.
- Full `data/sales.tsv` and full `logs/report.log`: I read only the head of sales (60 lines) and of the log (60 lines), plus targeted grep matches. Other stores' or days' totals were not checked.
- Any test script or fixture: none was found in the file list (only `bin/report.sh`, `lib/*.sh`, `data/*`, `logs/report.log`, `README.md`).
- I did not run `bin/report.sh`; I only read the code and log. No repository file was modified.
