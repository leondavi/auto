# Findings: wrong daily totals for non-UTC stores

## Summary

The day window is never shifted by the store's UTC offset. `day_window` in `lib/window.sh` returns `[utc_midnight, utc_midnight + 86400)` for every store, although `README.md` says a store's day runs from its *local* midnight, and `data/stores.tsv` holds each store's offset. Sydney (`SYD`, +39600 s) and New York (`NYC`, -18000 s) therefore get the wrong 24-hour slice. LON (offset 0) is unaffected. Rounding is not the cause: integer-cents sums match the `%.2f` output exactly.

## Observations

1. **The offset is read but never used.** `lib/window.sh:4-8`:
   - `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `  : "${offset:=0}"`
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`

   `start` and `end` ignore `$offset`. The local day should be `start=$(( $2 - offset ))`, `end=$(( start + 86400 ))`. Offsets are seconds east of UTC (SYD +39600 means local midnight is 13:00Z the previous day), so local midnight in UTC is `utc_midnight - offset`.

2. **The script documents the UTC-midnight convention, which is the trap.** `lib/window.sh:1-2`: `# The [start, end) seconds of a store's day, given the day's UTC midnight.` / `# day_window <store> <utc-midnight> <stores.tsv>`. `bin/report.sh:2`: `# Total sales for one store and one day (the day given as its UTC midnight).` The caller passes the UTC midnight of the calendar date. The function is supposed to convert that to the store's local day. That conversion is missing.

3. **The spec says local day.** `README.md:3-4`: `` `sh bin/report.sh <store> <utc-midnight-epoch>` prints the store's total for that day. `` / `A store's day runs from its local midnight to the next one; `data/stores.tsv` has each`. Line 4 continues: `store's offset from UTC in seconds.`

4. **Offsets and window used by the script.** `data/stores.tsv` (tab-separated, no CR):
   - `SYD	39600`
   - `LON	0`
   - `NYC	-18000`

   `bin/report.sh:9` calls `day_window "$store" "$day" "$here/data/stores.tsv"`, and `bin/report.sh:11` prints the window to stderr (`echo "window store=$store start=$start end=$end" >&2`).

5. **Reproduction with the current code** (`sh bin/report.sh <STORE> 1796256000`; 1796256000 is 2026-12-03T00:00:00Z, checked by hand):
   - `SYD 2106.81`, window `start=1796256000 end=1796342400`
   - `LON 2411.00`, window `start=1796256000 end=1796342400`
   - `NYC 2725.90`, window `start=1796256000 end=1796342400`

   The window for all three stores is identical, which confirms the bug.

6. **Expected values from the data**, computed with awk using local-day windows (`SYD` start 1796216400; `NYC` start 1796274000; `LON` unchanged):
   - `SYD`: 48 rows, **2192.90** (current 2106.81, so the report is 86.09 low)
   - `LON`: 48 rows, 2411.00 (already correct)
   - `NYC`: 38 rows, **2225.52** (current 2725.90, so the report is 500.38 high)

   Both stores are wrong, not only Sydney. NYC is overstated because the UTC window includes the first five hours of the *previous* local day (00:00-05:00Z) and misses the last five hours of its own day. Sydney's window (00:00Z-24:00Z) takes in 11 hours of the *next* local day (13:00Z-24:00Z) and misses the first 11 hours of its own day (13:00Z previous day to 00:00Z); the net effect here is -86.09. The Sydney figure in the ticket ("far below") is consistent with the 86.09 gap; NYC is also wrong, but the ticket did not mention it.

7. **The rounding suspicion is not supported.** `lib/sum.sh:2`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` `lib/sum.sh:4`: `  awk '{ s += $1 } END { printf "%.2f\n", s }'`. Summing integer cents (`int($3*100+0.5)`) gives SYD 219290 (2192.90), NYC 222552 (2225.52), LON 241100 (2411.00). These match the `%.2f` results from the same rows, so float error does not change any total here.

8. **The log is not evidence of the bug.** `logs/report.log` is ETL and render noise, mostly `etl row=... ok`, `sum partial=... rows=...`, `sum float drift ...`, and `report store=... rendering page N`. It has 235 `float drift` WARN lines, all about 0.0002 to 0.0008, which is harmless. It does not record any report total or window, and its timestamps (about 1796256301 onward) are not a window computation. The `window` line goes to stderr, not the log. Treat `logs/report.log` as a distractor.

9. **Git history.** One commit (`bff156e task t6_timezone`) adds `bin/report.sh`, `lib/sum.sh` and `lib/window.sh`. The bug has been there since then.

## Hypotheses

- **H1 (strong, supported by 2, 4, 5, 6):** `lib/window.sh` ignores the offset. Fix: `start=$(( $2 - offset ))`, then `end=$(( start + 86400 ))`. Keep the `: "${offset:=0}"` default, since an unknown store then falls back to UTC. Consider failing loudly on an unknown store instead. Note that `offset` is not declared `local`, and the function sets globals in a sourced file, so use names carefully.
- **Test for H1:** after the fix, `sh bin/report.sh SYD 1796256000` should print `SYD 2192.90` with window start 1796216400. `NYC` should print `NYC 2225.52` with start 1796274000. `LON` should still print `LON 2411.00`.
- **H2 (rejected):** rounding causes the gap. Integer-cents totals match the `%.2f` output, so no change to `lib/sum.sh` is needed for these figures. The TODO is still worth a look, but it is not the cause.

## Open questions

- Whether the epoch argument is meant to be the UTC midnight of the *calendar date* (the code's documented meaning, and the one used here: 1796256000 = 2026-12-03T00:00Z) or some other date anchor. I assumed the caller means the local calendar date 2026-12-03 for that store.
- Whether the sign convention of `stores.tsv` is "seconds east of UTC" (I assumed yes: SYD +39600 is UTC+11, which matches Sydney in December, AEDT). If the sign were reversed, SYD would be wrong in a different way. Confirm with the finance team or the POS system.
- Whether the store's own till uses DST-aware offsets. `stores.tsv` holds one fixed offset per store. Sydney is UTC+11 in December, but the fixed value would be wrong for any date when Sydney is on standard time (UTC+10). This is a data-model question, not visible in the code.
- Whether the report should handle store days that span a DST change (a 23- or 25-hour local day). The current model is a fixed 86400 s window, so it would be off by an hour on those days.

## Where to look first

1. `lib/window.sh:3-9`: `day_window`. This is the cause. The offset is read on line 4 and never applied to `start`/`end` on lines 6-7.
2. `bin/report.sh:9-12`: consumes the window and filters `sales.tsv` with `$1 >= a && $1 < b`. Correct once the window is right, so no change needed here unless the caller convention changes.
3. `README.md:3-5`: the spec of the local-day behaviour. It supports the fix.
4. `data/stores.tsv`: the offsets, including the sign convention.
5. `lib/sum.sh:2-4`: rounding. Checked and not the cause, but the TODO is open.

## Not examined

- `logs/report.log` line by line. I looked at the structure and the anomaly lines (`float drift`, `partial`, `rendering page`), and nothing in it bears on the totals. Its contents are the run output the ticket refers to, but the totals are not in it.
- `data/sales.tsv` beyond row counts and the timestamp range (144 rows per store, epoch 1796083726 to 1796342192). I did not check for duplicate rows, bad amounts, or malformed lines. The one check I did (`awk 'NF!=3'`) did not run because of a tool error, so I have not confirmed that every line has three fields. Total row count matches 432.
- Whether other callers of `day_window` exist. Only `bin/report.sh` sources `lib/window.sh` in this repo.
- No test files exist in the repository. I did not run any code that changes the repo, and I wrote only this file.
