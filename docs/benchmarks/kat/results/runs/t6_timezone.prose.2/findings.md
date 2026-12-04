# Findings: daily sales report wrong for SYD/NYC

## Summary

The cause is a timezone bug, not rounding. `day_window` in `lib/window.sh` reads each store's UTC offset and then never uses it, so every store's "day" is the UTC day. Only LON (offset 0) is correct. The fix belongs in `lib/window.sh` (`day_window`), not in `lib/sum.sh` or `bin/report.sh`.

## Observations

1. **The offset is read but not applied.** `lib/window.sh:4`:
   `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   `lib/window.sh:6-7`:
   `  start=$2`
   `  end=$(( $2 + 86400 ))`
   Nothing after line 4 references `$offset`. The window is `[utc_midnight, utc_midnight + 86400)` for every store.

2. **The README specifies local-midnight windows.** `README.md:3-4`:
   "`sh bin/report.sh <store> <utc-midnight-epoch>` prints the store's total for that day. A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds."

3. **Offsets are in seconds east of UTC.** `data/stores.tsv:1` `SYD	39600` (UTC+11, AEDT in December), `data/stores.tsv:2` `LON	0`, `data/stores.tsv:3` `NYC	-18000` (UTC-5, EST in December). So the correct start is `start = utc_midnight - offset` and `end = start + 86400`. For SYD that is 1796256000 - 39600 = 1796216400.

4. **The total is computed over the wrong window.** `bin/report.sh:9-12` passes the UTC window to awk: `awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts`. The awk filter itself is fine. The window it receives is wrong.

5. **Results I observed.** I used utc_midnight = 1796256000 for 2026-12-03 (see Open questions for how I derived it). Running the script as-is (`sh bin/report.sh <store> 1796256000`):
   - `SYD 2106.81` (window 1796256000..1796342400)
   - `LON 2411.00` (correct, offset 0)
   - `NYC 2725.90`

   Recomputing with the correct local window by hand in awk:
   - SYD: 2192.90 (48 rows, window 1796216400..1796302800). The buggy result is 86.09 low, because it drops 22 rows worth 1018.10 that fall before the UTC midnight and includes 22 rows worth 932.01 from after the local end.
   - NYC: 2225.52 (38 rows, window 1796274000..1796360400). The buggy result is 500.38 high.
   - LON: no change expected (offset 0).

   The bug moves totals in both directions, so "some stores" fits. The "far below" report for SYD is consistent with SYD being low, though the gap I computed is about 4%, not dramatic. The till total was not provided, so I could not check it.

6. **Log noise, not the cause.** `logs/report.log` contains many `WARN  sum     float drift 0.000xxx in partial (rounded at end)` lines and `DEBUG sum partial=...` lines. Nothing in this repo emits those messages, so they come from another process or a stale run. `lib/sum.sh:4` sums with awk floats and rounds once with `%.2f`. Rounding at the end of two-decimal amounts cannot produce hundreds of units of error. The `float drift` values of about 0.0004 are far smaller than any amount that matters here. Do not chase them as the fix.

7. **Unknown stores silently become UTC.** `lib/window.sh:5` `: "${offset:=0}"` means a store missing from `stores.tsv` gets offset 0 with no error. This is worth knowing for the fix. Whether to fail loudly is a design choice.

8. **Stale TODO in `lib/sum.sh:2`:** `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` This is a red herring. It looks related to the report, but it is not the bug.

## Hypotheses

- **H1 (primary, strongly supported by the code):** `day_window` ignores the offset. Fix: in `lib/window.sh`, set `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`. `offset` is a string from awk, so arithmetic expansion handles it.
  - Test: after the fix, `sh bin/report.sh SYD 1796256000` should print a total of 2192.90, and `sh bin/report.sh NYC 1796256000` should print 2225.52. LON should still print 2411.00.
- **H2 (possible, not verified):** the report should also handle DST. `stores.tsv` has fixed offsets. For 2026-12-03 both fixed offsets match real local time (AEDT and EST), so this does not affect this day. On other dates the fixed offsets are off by an hour: NYC in summer is EDT (-14400), and Sydney in southern winter is AEST (+36000). Fixing that needs real timezone rules (e.g. `TZ=Australia/Sydney date`), which is a bigger change. Probably out of scope for this fix, but flag it.
- **H3 (unconfirmed):** the till figures may use a different day boundary (for example a store-business day ending at a fixed hour). I cannot check this without the till data.

## Open questions

- **Epoch of 2026-12-03 00:00 UTC.** I computed it by hand as 1796256000 (2026-01-01 = 1767225600, plus 336 days × 86400). The `date` command was refused in this environment, so I could not double-check it. Consistency check: the first log entry is 1796256301, about 5 minutes after this value, which fits a run shortly after that midnight. The next agent should confirm with `date -u -j -f ... +%s` or a test if it has permission.
- **Till totals.** The actual till figure for Sydney 2026-12-03 is not in the repo. I cannot confirm "far below" from data here.
- **Which day "2026-12-03" means for each store.** The report's argument is a UTC midnight. Whether the caller passes the UTC midnight for the calendar date, or the local date, is not visible in the repo. The README suggests UTC midnight is the argument for all stores.
- **Who runs the report and with what argument.** No cron or caller script is in the repo, so I could not see last night's invocation. `logs/report.log` has no `window` lines, so I could not confirm the epoch the nightly run used.

## Where to look first

- `lib/window.sh` (especially lines 4-8): the offset is read and dropped here. This is the fix location.
- `README.md:3-4`: the spec for local-midnight windows.
- `bin/report.sh:9-12`: consumer of `day_window`. It should not need changes, but check that `set -- $(day_window ...)` still word-splits correctly after the fix.
- `data/stores.tsv`: offset source and sign convention.

## Not examined

- `lib/sum.sh` beyond the TODO and awk line: the rounding is fine, and I did not find a fault there.
- `data/sales.tsv` in full: I checked that all 432 rows have two-decimal amounts and store codes SYD/LON/NYC (144 each), and I checked the timestamp range. I did not check for duplicate rows or out-of-order timestamps.
- `logs/report.log` beyond filtering WARN/INFO/DEBUG lines and store lines: the `float drift` and page-rendering lines do not appear to affect totals.
- Git history: `git status` was clean, and the single visible commit is `d672d8a task t6_timezone`. I did not review the diff.
- No files in the repo were modified. The only file I created is this `findings.md`.
