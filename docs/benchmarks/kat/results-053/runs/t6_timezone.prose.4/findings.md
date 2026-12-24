# Findings: Sydney daily total wrong for 2026-12-03

## Summary

The report uses UTC midnight as the start of every store's day and ignores each store's timezone offset, so SYD's day window is 10 hours late. Five SYD sales that belong to 2026-12-03 local time are dropped, and the total is far too low. The float rounding in `lib/sum.sh` is real but tiny (drift about 0.0005) and does not explain the gap.

## Observations

1. **The offset is read but never used.** `lib/window.sh:4-5` loads the offset and defaults it to 0, and then it is never referenced again:
   - `lib/window.sh:4`: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `lib/window.sh:5`: `  : "${offset:=0}"`
2. **The window is UTC, not local.** `lib/window.sh:6-8`:
   - `  start=$2`
   - `  end=$(( $2 + 86400 ))`
   - `  echo "$start $end"`
   
   The README says a store's day runs from its local midnight (`README.md:4`: `A store's day runs from its local midnight to the next one; data/stores.tsv has each`). The code does not do that.
3. **SYD offset is +39600.** `data/stores.tsv:1`: `SYD	39600`. For a store at UTC+11, local midnight is `day - offset`. The correct start is `1796256000 - 39600 = 1796216400`, and the end is `1796302800`.
4. **The log confirms the bug.** `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`. The log records `tz_offset=39600`, yet the start is still the UTC midnight `1796256000`.
5. **Five SYD rows fall in the local day but are excluded.** In `data/sales.tsv` (rows 217, 226, 280, 283, 286), these timestamps lie in `[1796216400, 1796256000)`:
   - `1796217556	SYD	40.77` (line 223)
   - `1796219471	SYD	25.75` (line 226)
   - `1796251306	SYD	22.38` (line 280)
   - `1796253737	SYD	14.09` (line 283)
   - `1796255591	SYD	85.46` (line 286)
   
   Their sum is 188.45. The lines are at `data/sales.tsv:223`, `:226`, `:280`, `:283`, `:286`. The exact line numbers come from the grep output, which I have not re-verified against the file.
6. **Rows just before the local day are correctly excluded.** `1796212269` (19.51), `1796214489` (22.54), and `1796215373` (15.77) are before `1796216400`, so they belong to 2 Dec local and should stay out.
7. **Rounding is probably not the cause.** `lib/sum.sh:2`: `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` The float drift in `logs/report.log:13` and `:28` (`0.000477`, `0.000344`) is under one cent. A cents-level rounding error cannot make the total "far below" the till figure. Floats only become a concern if the sum is later rounded per row or compared exactly.
8. **Two different window log formats exist.** `bin/report.sh:11` prints `window store=$store start=$start end=$end` to stderr, with no `tz_offset` field. The log line at `logs/report.log:1212` includes `tz_offset=39600`. So the log may come from a different or older version of the script, which I did not find in the repo.

## Hypotheses

- **Main cause (strong):** `day_window` ignores `offset`. The fix belongs in `lib/window.sh`, not `bin/report.sh`. The start should be `$2 - offset` and the end `$2 - offset + 86400`. Because `offset` defaults to 0 when the store is missing, this also changes behavior for unknown stores. That may be acceptable, but it should be decided explicitly.
- **Test:** run `sh bin/report.sh SYD 1796256000` and check that the stderr window is `start=1796216400 end=1796302800`. Then confirm the total rises by about 188.45 (the five rows above) compared with the current output. Compare `logs/report.log:1214` (`SYD rows=48 total=141236.17`) against the new run.
- **Negative offsets:** for NYC (`-18000`), the start should be `day + 18000`. The formula `$2 - offset` handles both signs, so check that NYC is also correct after the change.

## Open questions

- What does the finance team's "till" total use as the day boundary? I assumed local midnight, as the README says. This should be confirmed against the till figure before treating it as the expected number.
- Is the sum rounding ever a real problem? The TODO in `lib/sum.sh:2` suggests finance asked about it. It is not the cause of this report, but it may still matter. I did not test whether `%.2f` on a float total gives the same cents as the till.
- Does the log format (`tz_offset=`) come from another script version? This affects whether the log is evidence about the current code.

## Where to look first

- `lib/window.sh:4-8`: the offset is loaded but not applied, and the window is computed from UTC. This is the fix location.
- `data/stores.tsv:1`: SYD offset `39600`.
- `README.md:3-5`: the documented rule that a store's day runs from local midnight.
- `bin/report.sh:9-11`: calls `day_window` and prints the window for debugging. No change is needed here, but it is the place that will show the new window.
- `logs/report.log:1212-1214`: the SYD run with `tz_offset=39600` and `total=141236.17`.

## Not examined

- `lib/sum.sh` rounding behavior with real data. I looked at the code and the log warnings, but did not compute the sum exactly. The float point is a side issue.
- `.git` history. The repo has one commit (`9ca98e4 task t6_timezone`), and I did not look at its diff.
- The full `data/sales.tsv` (about 300 lines). I only searched for the SYD rows near the window boundaries, so there may be other mis-bucketed rows I did not see. The next agent should recompute the full SYD total with the corrected window to confirm.
- The rest of `logs/report.log` (139 KB). I read only the first 30 lines and the SYD and window lines.
- Other stores' results beyond NYC's window line. LON offset is 0, so it is unaffected by the bug.
