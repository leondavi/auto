# Findings: Sydney daily sales too low for 2026-12-03

## Summary
The report's day window ignores each store's timezone offset. `day_window` in `lib/window.sh` computes the offset but never applies it, so every store is summed over UTC midnight-to-midnight instead of its local day. For SYD (UTC+11 = `39600`) this drops roughly the first 11 hours of the local day and pulls in 11 hours of the next day. The cause is in `lib/window.sh`, not in the rounding code. The float-drift warnings are sub-cent and are not the reason for the large gap.

## Observations

1. **Offset is computed and then discarded.** `lib/window.sh:4`
   `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   `lib/window.sh:7` (the window is built from the UTC midnight only):
   `  end=$(( $2 + 86400 ))`
   `lib/window.sh:6` sets `start=$2`. The `offset` variable is never used after `lib/window.sh:5`. The window is `[day, day+86400)`, with no `- offset`.

2. **The run log confirms the wrong window was used for SYD.** `logs/report.log:1212`
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   `start=1796256000` is 2026-12-03 00:00 UTC. The log even records `tz_offset=39600`, so the offset was known at run time and still not applied. For SYD, the correct local-day window is `start = 1796256000 - 39600 = 1796216400` and `end = 1796216400 + 86400 = 1796302800`. The current window is `[1796256000, 1796342400)`, which differs by 39600 s at both ends.

3. **Unknown stores silently get offset 0.** `lib/window.sh:5`
   `  : "${offset:=0}"`
   A store missing from `data/stores.tsv` falls back to UTC with no error. This is the same class of bug and hides misconfiguration. It is worth fixing with the main change, or at least failing loudly.

4. **Report invokes the window with the UTC midnight.** `bin/report.sh:9`
   `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`
   `bin/report.sh:2` and `README.md:3` both say the day argument is "the day given as its UTC midnight". `README.md:4-5` says "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds." So the README specifies the intended behaviour, and the code does not implement it. The caller contract (UTC midnight in) is consistent with the fix: subtract the offset inside `day_window`, and keep the argument as-is.

5. **Offsets in the data.** `data/stores.tsv`:
   `SYD	39600`
   `LON	0`
   `NYC	-18000`
   The sign convention is "local = UTC + offset", so local midnight is at UTC `day - offset`. SYD's offset is +11 h. The NYC offset is negative and would shift its window the other way (`start = day + 18000`). Make sure the fix handles negative offsets correctly.

6. **Rounding is not the cause.** `lib/sum.sh:2` has a TODO about rounding, and `lib/sum.sh:4` is `    awk '{ s += $1 } END { printf "%.2f\n", s }'`. The log has 144 `WARN sum float drift` lines, e.g. `logs/report.log:13` `1796256323 WARN  sum     float drift 0.000477 in partial (rounded at end)`. All drift values seen are below 0.001, so they are a fraction of a cent. Float summation is not a plausible source of a gap large enough to be reported as "far below" the till total. Rounding is a secondary concern at most; it could be checked after the window fix by comparing against exact cent totals.

7. **Sales data format.** `data/sales.tsv` is tab-separated `<unix-seconds> <store> <amount>`, e.g. line 1 `1796084774	SYD	52.38`. The window filter in `bin/report.sh:12` uses `$1 >= a && $1 < b` on the first column, which is correct for half-open intervals. The filter is fine; only the bounds are wrong.

## Hypotheses

- **H1 (main, strongly supported):** Fix `day_window` in `lib/window.sh` to apply the offset: `start=$(( $2 - ${offset:-0} ))` and `end=$(( start + 86400 ))`. Test: run `sh bin/report.sh SYD 1796256000` and confirm the logged window is `start=1796216400 end=1796302800`. Also confirm LON (offset 0) output is unchanged and NYC shifts by +18000 s.
- **H2:** Stores with no row in `stores.tsv` currently get UTC silently. Test: run `sh bin/report.sh XYZ 1796256000` and see whether it reports a window with no error. Decide whether it should fail instead.

## Open questions

- Whether `logs/report.log` line 1212 is the only SYD run, or whether other days/runs are also affected. I did not check every run.
- Whether the till totals are exact to the cent. I did not compute the expected SYD total from `data/sales.tsv`, so I cannot give the exact correct figure. The next agent can compute it with the corrected window and compare with the till.
- Whether the finance concern about rounding matters after the window fix. The drift is sub-cent, so it probably does not change the result, but I have not verified it against an exact cent sum.

## Where to look first

- `lib/window.sh` lines 4-8: the offset is read (line 4), defaulted (line 5), and not used (lines 6-7). This is the fix site.
- `logs/report.log:1212`: the evidence line showing the wrong window alongside `tz_offset=39600`.
- `bin/report.sh:9-12`: caller of `day_window`. No change is needed here if `day_window` returns the corrected bounds.
- `README.md:3-5`: the specified behaviour (local midnight to next local midnight).

## Not examined

- I did not run any scripts. Shell execution beyond file reads and searches was not available to me (a `git log` call was refused), so the claims above come from reading the code and log, not from re-running `bin/report.sh`.
- I did not sum SYD sales in the correct window, so the expected corrected total is not known here.
- I did not review the git history beyond the HEAD commit `cf8c183 task t6_timezone`, and I did not examine tests (none were listed in the repo).
- I did not read most of `logs/report.log` beyond targeted searches; the ETL and sum lines were sampled, not reviewed in full.
