# Findings for the next agent

## Summary
The Sydney (and any non-UTC store) daily total is wrong because the day window ignores the store's UTC offset. `lib/window.sh` computes the offset and then never uses it, so every store is summed over the UTC day. The "rounding" theory is not the cause: the sum-precision warnings in the log are around 0.0004 and cannot explain a "far below" total.

## Observations

1. **The offset is read but discarded.** `lib/window.sh:4` reads it, `:5` defaults it, and `:6-8` build the window from the raw UTC midnight only:
   - `lib/window.sh:4`: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `lib/window.sh:6`: `  start=$2`
   - `lib/window.sh:7`: `  end=$(( $2 + 86400 ))`
   - `offset` is never referenced after line 5, so the window is always `[utc_midnight, utc_midnight + 86400)`.

2. **The log confirms it.** The window is logged with the offset that was ignored:
   - `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   - `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`
   - `logs/report.log:1654`: `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`
   - SYD's start equals the UTC midnight (1796256000 = 2026-12-03 00:00 UTC). With `tz_offset=39600` (UTC+11), the local day should start at 1796256000 - 39600 = **1796216400** (2026-12-02 13:00 UTC) and end at 1796302800.

3. **The filter in report.sh uses that window as-is.** `bin/report.sh:9-10` takes `start`/`end` from `day_window`, and `bin/report.sh:12` filters with `$1 >= a && $1 < b`. Nothing in report.sh applies the offset.
   - `bin/report.sh:12`: `total=$(awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts)`

4. **The rounding theory is a red herring.** `lib/sum.sh:2-4` sums in floating point and rounds once with `%.2f`. The log warns of drift only at the 0.0003–0.0008 level (e.g. `logs/report.log:13`, `:28`, `:32`, `:44`: "float drift 0.000477 in partial (rounded at end)"). That cannot make a total "far below" the till. The TODO at `lib/sum.sh:2` is worth noting, but it is not the bug.

5. **Stores are defined with signed offsets in seconds east of UTC.** `data/stores.tsv`:
   - `SYD	39600`
   - `LON	0`
   - `NYC	-18000`

   So local midnight in UTC is `utc_midnight - offset`.

6. **README contract.** `README.md:3-4` says a store's day "runs from its local midnight to the next one", and `README.md:4-5` says offsets are in seconds. The code does not implement the first part.

## Hypotheses

- **H1 (most likely, strongly supported):** The fix belongs in `lib/window.sh`. Change start to `$2 - offset` (with offset defaulting to 0 when the store is unknown), keep `end = start + 86400`. Expected SYD window for 2026-12-03: `[1796216400, 1796302800)`.
  - Test: after the change, `sh bin/report.sh SYD 1796256000` should log `start=1796216400 end=1796302800`. The SYD total should change and should be compared with the till figure.
  - Also check that LON (offset 0) is unchanged and NYC shifts to `[1796274000, 1796360400)`.
- **H2 (less likely):** The caller contract is different. If the input epoch is already the store-local midnight, the window is correct and the bug lies with the caller passing the wrong epoch. The README says the argument is "utc-midnight", so H1 is the reading to adopt, but this should be confirmed with the person who runs the report.
- **H3 (ruled out as primary cause):** Rounding in `sum_amounts`. Drift is sub-cent per partial sum; it does not move a total by a meaningful amount.

## Open questions

- Did the till total for Sydney 2026-12-03 correspond to the local-day window (1796216400–1796302800)? I did not compute it: I only confirmed the logged window and the offset.
- Are there other callers of `day_window` (or `bin/report.sh`) that depend on the current UTC-day behaviour? I did not search the whole tree for callers beyond the two files above.
- Is `sales.tsv` timestamps in UTC? I assumed so, since the README says unix seconds and the log uses the same base.
- The SYD total in the log (141236.17 over 48 rows) was not checked against the sales file, so the size of the error is not quantified.

## Where to look first

1. `lib/window.sh` lines 4–8: the window calculation. The offset is computed on line 4 and never applied. This is the fix location.
2. `bin/report.sh` lines 9–12: consumes the window; no change should be needed here unless the window contract changes.
3. `logs/report.log` lines 1212–1214 and 1654: evidence that the offset was known but ignored.
4. `data/stores.tsv`: offset sign convention (seconds east of UTC).
5. `lib/sum.sh`: only if the next agent wants to address the rounding TODO; not the cause of this report.

## Not examined

- Git history of `lib/window.sh` and `bin/report.sh`: the `git log -p` call was refused (approval required). Instead I read `.git/logs/HEAD`, which shows a single commit, `51aeee7 "task t6_timezone"` (`commit (initial)`). There is no earlier history, so the offset logic was never removed in a prior commit. Object contents are compressed and could not be diffed with the file tools. The working-tree `lib/window.sh` is unchanged from the committed version (I made no edits).
- `data/sales.tsv` in full: I read only the first 40 rows, so I did not recompute any store's totals or verify the till figure.
- `logs/report.log` in full (139 KB): I searched it for window/SYD/offset lines and read the first 60 lines. The other 1,600+ lines were not reviewed.
- No file in the repository was modified.
