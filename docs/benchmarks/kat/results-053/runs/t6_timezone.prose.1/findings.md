# Findings: Sydney daily total wrong (2026-12-03)

## Summary
The day window is never shifted by the store's UTC offset. `lib/window.sh` reads the offset from `data/stores.tsv` and then ignores it, so every store (SYD, NYC, LON) is summed over UTC midnight to UTC midnight. For SYD (+39600 s) the window is 11 hours late, so its total is wrong. The rounding theory is a side issue: `sum_amounts` only affects cents, not the size of the gap.

## Observations

1. `lib/window.sh:4` reads the offset and `lib/window.sh:5` silently defaults it to 0 if empty. The value is never used after this:
   `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   `  : "${offset:=0}"`
2. `lib/window.sh:6-7` sets the window from the UTC midnight with no offset applied:
   `  start=$2`
   `  end=$(( $2 + 86400 ))`
   A store's local midnight is UTC midnight minus its offset, so the correct start is `$2 - offset`. For SYD (+39600) it should be `1796216400`, not `1796256000`.
3. `logs/report.log:1212` shows the bad window for SYD, with the offset logged but unused:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   `logs/report.log:1214` then reports `1796258697 INFO  report  SYD rows=48 total=141236.17`.
   `logs/report.log:1654` shows NYC (offset -18000) with the same unshifted start, `start=1796256000 end=1796342400 tz_offset=-18000`. NYC is wrong too, in the other direction.
4. `data/stores.tsv:1` `SYD	39600`, `data/stores.tsv:2` `LON	0`, `data/stores.tsv:3` `NYC	-18000`. The offset is in seconds east of UTC.
5. `README.md:4-5` states the intended semantics: a store's day runs from its local midnight to the next one, and `stores.tsv` holds the offset in seconds. The code does not do this.
6. `lib/sum.sh:2-4` has a TODO about rounding, and the log has `WARN sum float drift` lines (e.g. `logs/report.log:13`, `:28`, `:32`). The drift is about 0.0003 to 0.0008, so it cannot explain a "far below" total. Treat it as cosmetic.
7. `bin/report.sh:11` prints the window to stderr without the offset (`window store=$store start=$start end=$end`). The log line at 1212 includes `tz_offset=`, which the current script does not print. The log was probably written by a different version of the script, or a different logger. Worth checking git history.
8. `data/sales.tsv` has 144 SYD rows, and the file is not sorted by timestamp. Timestamps for SYD in the first rows are around 1796084000, which is outside the 2026-12-03 window either way, so the sample does not show the exact effect.

## Hypotheses
- **H1 (main):** Missing offset in `day_window`. Fix: compute `start=$(( $2 - ${offset:-0} ))` and `end=$(( start + 86400 ))` in `lib/window.sh`. Test: for SYD 2026-12-03, the window should be `[1796216400, 1796302800)`. Rerun `sh bin/report.sh SYD 1796256000` and compare with a hand sum of `data/sales.tsv` rows whose timestamp falls in that range. Check that LON is unchanged (offset 0) and that NYC moves to `[1796274000, 1796360400)`.
- **H2 (minor):** The `:=0` default hides a missing or misspelled store in `stores.tsv`, which would silently give UTC. Consider failing loudly when the store is not found.
- **H3 (minor):** Round once at the end is already done in `sum_amounts`, so the rounding concern is not the bug. Do not change it to fix this issue.

## Open questions
- Which version of the script produced `logs/report.log`? Its window line includes `tz_offset`, and the current `bin/report.sh:11` does not. `git log -p` on `bin/report.sh` and `lib/window.sh` may explain it. The repo has a single commit (60b5d64), so history may be limited.
- The exact Sydney total I should expect. I did not compute it because the sandbox only allowed simple reads. The expected total is the sum of SYD rows in `[1796216400, 1796302800)`.
- Whether the report is meant to cover multiple days or a DST-aware offset. The store file has a fixed offset, so DST (AEDT/AEST) changes are not handled. For 2026-12-03 Sydney is on AEDT (+11), which matches 39600, so the fixed offset is fine for this case.

## Where to look first
- `lib/window.sh` lines 4-8: the actual bug is here.
- `bin/report.sh` lines 9-12: consumes the window; no change expected, but check how `set -- $(day_window ...)` splits the output.
- `data/stores.tsv`: confirm the sign convention (SYD positive, east of UTC).
- `logs/report.log` lines 1212-1214 and 1654: evidence of the bug.

## Not examined
- `.git` history beyond the HEAD commit. Not needed to locate the bug, but it would explain the log/script mismatch.
- The full `logs/report.log` (139 KB). I read the first 60 lines and searched for window, offset, ERROR and SYD. The ETL and sum lines are not related to the window.
- Running the script. Shell commands other than simple reads were restricted, so I did not execute `bin/report.sh` or compute the expected total. Treat H1 as a strong hypothesis, not a verified result.
- `data/sales.tsv` beyond the first 40 rows and the SYD count. The sales file is not sorted, so the next agent should filter by window rather than by position.
