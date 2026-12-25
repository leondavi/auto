# Findings: Sydney daily total wrong (2026-12-03)

## Summary

The window function ignores each store's UTC offset, so every store's "day" is computed as the UTC day (UTC midnight to UTC midnight + 86400). For SYD (+39600 s) this selects the wrong 24 hours of sales. The cents/rounding suspicion is a side issue: float drift is tiny (see Observations 4–5) and does not explain the gap. The fix belongs in `lib/window.sh` (`day_window`), not in `lib/sum.sh`.

## Observations

1. **The offset is read but never used.** `lib/window.sh:4-8`:
   - line 4: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - line 5: `  : "${offset:=0}"`
   - line 6: `  start=$2`
   - line 7: `  end=$(( $2 + 86400 ))`
   
   `start` and `end` are derived only from the UTC-midnight argument `$2`. `offset` is never referenced after line 5. The README (`README.md:4`) says "A store's day runs from its local midnight to the next one", so this contradicts the documented behaviour.

2. **The log shows the un-shifted window for SYD.** `logs/report.log:1212`:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   `start=1796256000` is 2026-12-03 00:00 UTC. Sydney's local midnight is 1796256000 − 39600 = **1796216400**, and its end is **1796302800**. The log also prints `tz_offset=39600`, yet the window was not adjusted by it.

3. **Driver script passes the UTC midnight straight through.** `bin/report.sh:9`:
   `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`
   and `bin/report.sh:12` filters with `$1 >= a && $1 < b`. The filter is correct for whatever window it receives; the bug is in the window.

4. **Sum rounding is a red herring (magnitude is tiny).** `lib/sum.sh:2` has the comment `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` The log's float drift warnings are all sub-cent, e.g. `logs/report.log:1205` `float drift 0.000717`, `logs/report.log:1217` `float drift 0.000163`. Summing with awk floats and rounding once cannot shift a day's total by hundreds or thousands.

5. **Log total and current data disagree.** `logs/report.log:1214`:
   `1796258697 INFO  report  SYD rows=48 total=141236.17`
   I recomputed from the current `data/sales.tsv` (432 lines, all well-formed, matching `^\d+\tSTORE\t\d+(\.\d+)?$`):
   - UTC-midnight window [1796256000, 1796342400): 48 rows, total **2106.81**. This matches the code's behaviour, but not the logged total of 141236.17.
   - Sydney-local window [1796216400, 1796302800): 48 rows, total **2192.90**.
   
   So for the 2026-12-03 window, the expected correction is about +86.09 (2192.90 − 2106.81), with the same row count. The logged 141236.17 is about 67× the recomputed value and cannot come from these rows. Either the log was produced from a different `SALES` file (`bin/report.sh:8` allows `SALES=` override), or the log/total is otherwise inconsistent. See Open questions.

6. **Only one large-amount check was run.** A query for SYD rows with amount > 100 inside the local window returned nothing, so there is no single outlier row driving the total.

## Hypotheses

- **H1 (primary, likely cause):** `day_window` must apply the store offset. Correct math: `start = utc_midnight − offset`, `end = start + 86400` (offset is in seconds, positive east of UTC: SYD +39600, NYC −18000, LON 0). For SYD on 2026-12-03 this gives [1796216400, 1796302800).
  - Test: `sh bin/report.sh SYD 1796256000` should print a window with `start=1796216400 end=1796302800` after the fix and a total of 2192.90 (currently the window is 1796256000–1796342400 and the total 2106.81). Also check LON (offset 0, should be unchanged) and NYC (offset −18000, start = 1796274000).
  - Note that `day` is defined as "the day given as its UTC midnight" (`bin/report.sh:2`). Confirm the caller's convention: is the epoch passed as UTC midnight of the calendar date, and is the local day for SYD the same calendar date? 1796256000 is 2026-12-03T00:00Z, so the arithmetic above assumes that.
- **H2:** `offset` lookup could also fail silently. `lib/window.sh:5` defaults to 0 when the store is missing from `stores.tsv`, which would hide a typo (e.g. a store code mismatch). Check that the store code matches exactly (`SYD` in both files; confirmed in `data/stores.tsv:1`).
- **H3 (not supported):** rounding. Only worth revisiting if the corrected total still differs from the till by cents; then consider summing integer cents in `lib/sum.sh`.

## Open questions

- Where does the till figure come from? The task says Sydney's till shows a larger total. I did not have the till number, so I cannot confirm 2192.90 is the target. The fix should be checked against the store's own till value if available.
- Why does the log report 141236.17 for SYD with 48 rows? Not reproduced from `data/sales.tsv`. Check whether `logs/report.log` came from a different sales file or a different run of `day_window`. Other stores' totals in the log (e.g. `logs/report.log:1208` LON, page renders) were not checked against the data.
- Does the daily job (not in repo) call `bin/report.sh` with UTC midnight for every store, or does it pass a store-local epoch? The fix assumes UTC midnight, as documented.
- Is the report expected to cover DST transitions? `stores.tsv` has fixed offsets, so a DST day would be wrong for SYD/NYC. Not in scope for this bug, but worth flagging.

## Where to look first

1. `lib/window.sh` lines 4–8: `offset` is read and discarded; `start`/`end` ignore it. This is the bug.
2. `bin/report.sh` lines 7–12: caller and filter. Works correctly given the window; no change needed for the basic fix.
3. `lib/sum.sh` line 4: awk float sum. Low priority; drift is sub-cent.
4. `logs/report.log` line 1212 and 1214: evidence of the bad window and the unexplained total.

## Not examined

- `.git` history: did not check whether `lib/window.sh` ever used `offset` (the `git log` / diff of the last commit `791a0df task t6_timezone` was not inspected). This could show whether the offset line was dropped in a recent change.
- Test files: none exist in the repo listing. No automated check was run; the expected totals above are from manual awk over `data/sales.tsv`.
- The other 2400+ log lines: only the lines near the SYD entry and the sample of sum/etl lines were read. Full scan for other stores' windows not done.
- Did not run `bin/report.sh` itself (would write to stderr only, but the task was investigation; the awk recomputation above covers the same logic).
