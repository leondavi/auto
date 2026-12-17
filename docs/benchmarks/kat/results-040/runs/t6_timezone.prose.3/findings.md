# Findings: wrong daily sales totals (Sydney 2026-12-03)

## Summary

The bug is a timezone bug, not rounding. `day_window` in `lib/window.sh` reads each store's UTC offset and then never uses it, so every store's "day" is the UTC day. Sydney (offset +39600 s) gets the wrong 24-hour window, and NYC (-18000 s) is wrong too. LON (offset 0) is unaffected, which fits "some stores". The fix belongs in `lib/window.sh`.

## Observations

1. **The offset is read but discarded.** `lib/window.sh:4-8`:
   - `lib/window.sh:4`: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `lib/window.sh:5`: `  : "${offset:=0}"`
   - `lib/window.sh:6`: `  start=$2`
   - `lib/window.sh:7`: `  end=$(( $2 + 86400 ))`
   - `lib/window.sh:8`: `  echo "$start $end"`

   `start` and `end` are computed from `$2` (the UTC midnight) alone. `offset` is never added to or subtracted from either value.

2. **The log confirms the UTC window was used.** `logs/report.log:1212`:
   `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   The start value 1796256000 is UTC midnight for 2026-12-03 (my derivation: 2026-01-01 00:00 UTC is 1767225600, plus 336 days × 86400 = 1796256000). The log line shows the offset was known (`tz_offset=39600`) but not applied.

3. **Sydney's total from that run.** `logs/report.log:1214`:
   `1796258697 INFO  report  SYD rows=48 total=141236.17`
   This total is computed over the UTC window, so it is not Sydney's local day.

4. **NYC has the same defect.** `logs/report.log:1654`:
   `1796259566 INFO  report  window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`
   NYC's window is also the UTC day, so its totals are wrong too. LON offset is 0, so its totals are correct by accident.

5. **Correct window for Sydney, 2026-12-03 (derived, not verified against the till).** Local midnight is UTC midnight minus the offset:
   - start = 1796256000 − 39600 = **1796216400**
   - end = 1796216400 + 86400 = **1796302800**

   The window should be `[1796216400, 1796302800)`, half-open, consistent with the `$1 >= a && $1 < b` test in `bin/report.sh:12`.

6. **The bin script passes the window through unchanged.** `bin/report.sh:9-10`:
   - `set -- $(day_window "$store" "$day" "$here/data/stores.tsv")`
   - `start=$1 end=$2`

   `bin/report.sh:12` is the awk filter that uses `start`/`end`:
   `total=$(awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts)`

   No change is needed here if `day_window` returns the corrected window.

7. **Rounding is a secondary, probably minor, issue.** `lib/sum.sh:2`:
   `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.`
   `lib/sum.sh:4`: `  awk '{ s += $1 } END { printf "%.2f\n", s }'`
   The log has many `WARN  sum     float drift 0.000xxx in partial (rounded at end)` lines (e.g. `logs/report.log:13`, `:28`, `:32`, `:44`). The drift is under 0.001 per partial, so it cannot explain a "far below" total. It is worth a later look but is not the cause.

8. **Data.** `data/sales.tsv` has 144 SYD rows and the timestamps are unix seconds. `data/stores.tsv:1` is `SYD	39600`, `:3` is `NYC	-18000`, `:2` is `LON	0`.

## Hypotheses

- **H1 (strong):** `lib/window.sh` ignores the offset, so Sydney's and NYC's days are shifted by 11 h and 5 h relative to local time. Test: after the fix, `sh bin/report.sh SYD 1796256000` should log `window store=SYD start=1796216400 end=1796302800` (the window line goes to stderr). Also confirm that rows near 1796216400 and 1796302800 change in or out of the total.
- **H2 (weak):** Float summation in `lib/sum.sh` causes cent-level errors. The drift warnings are tiny, so this should not account for the reported gap.

## Open questions

- The till figure for Sydney 2026-12-03 is not in the repo, so I could not confirm the expected total. The next agent should check the corrected total against the till if available.
- The `day` argument is documented as "utc midnight", but it is not clear whether callers pass it as UTC midnight for the local calendar date or for something else. I did not check the callers, since none exist in this repo besides `bin/report.sh`.
- Whether the offset should be applied with a fixed value (as in `stores.tsv`) or with a DST-aware timezone. `stores.tsv` stores a fixed offset, and 2026-12-03 is in AEDT (+11 h), so a fixed offset gives the right answer for that day, but it would be wrong on DST transition days.

## Where to look first

1. `lib/window.sh` lines 4–8. This is where the bug is. The fix is to use `$offset` to compute `start` (`start = $2 − offset`) and `end = start + 86400`, and to keep the `: "${offset:=0}"` default.
2. `logs/report.log:1212` and `:1654`. The window lines show the UTC window being used and the offset being ignored.
3. `bin/report.sh:9–12`. Only the consumer of the window. No change expected.
4. `lib/sum.sh:2–4`. The rounding TODO. Low priority.

## Not examined

- I did not run `sh bin/report.sh` or any other script. I only read the scripts and the log, following the instruction to change no files and keep the work read-only.
- I did not read the whole of `logs/report.log` (139 KB). I used targeted grep and line reads. I did not check every store's totals in the log.
- I did not look at `.git` history beyond the single commit (`9270995 task t6_timezone`) shown in the status.
- I did not verify the sales-sum arithmetic against the raw rows, so the expected Sydney total is not known.
