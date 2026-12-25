# Findings for the next agent

## Summary
The day window ignores the store's timezone offset. `day_window` reads `offset` from `data/stores.tsv` but never uses it, so every store (SYD included) is summed over UTC midnight to UTC midnight. For Sydney (+39600 s) that is the wrong 24 hours. Rounding is a red herring: the drift is ~0.0005 and cannot explain a "far below" total.

## Observations (most important first)

1. `lib/window.sh:4-8`: the offset is read and then discarded.
   - `offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   - `start=$2`
   - `end=$(( $2 + 86400 ))`
   - Nothing references `$offset` after line 5. The start should be `$2 - offset` (local midnight is UTC midnight minus offset), with `end = start + 86400`.

2. `README.md:4-5` defines the intended behaviour: "A store's day runs from its local midnight to the next one; `data/stores.tsv` has each store's offset from UTC in seconds."

3. `data/stores.tsv:1` and `:3`: `SYD	39600` (UTC+11) and `NYC	-18000` (UTC-5). LON is `0`.

4. `logs/report.log:1212`: `1796258694 INFO  report  window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   - `1796256000` is 2026-12-03 00:00 UTC. The window is therefore UTC midnight, with no offset applied.
   - Correct window for SYD 2026-12-03: start = 1796256000 - 39600 = **1796216400** (2026-12-02 13:00 UTC), end = **1796302800**.
   - Note: the current `bin/report.sh:11` prints `window store=$store start=$start end=$end` (no `tz_offset=`). The log line format does not match the current code, so the logged run may have used a different version of the script. Unverified.

5. `logs/report.log:1214`: `1796258697 INFO  report  SYD rows=48 total=141236.17`. This is the wrong SYD total, computed over the wrong window.

6. `logs/report.log:1654`: `window store=NYC start=1796256000 end=1796342400 tz_offset=-18000`. NYC is wrong the same way (should start at 1796256000 + 18000 = 1796274000).

7. `bin/report.sh:9-12`: calls `day_window` and then filters with `$1 >= a && $1 < b`. The filter is correct; the bug is only in the window values it receives.

8. `lib/sum.sh:2-4`: rounding. The TODO and the `float drift ... (rounded at end)` WARN lines in the log (e.g. `logs/report.log:13`, `:28`, `:32`, `:44`) show drift of about 0.0003–0.0008. This is sub-cent and cannot explain a large gap. Rounding is not the cause, though `sum_amounts` could be made to sum in integer cents as a separate hardening change.

9. `data/sales.tsv` (format `<unix-seconds> <store> <amount>`): 144 SYD rows total, sample rows at lines 1, 4, 7, 10 show the expected format. Timestamps there are about 2026-11-29, so the 2026-12-03 window contains only some of them.

## Hypotheses
- **H1 (strong):** the cause is the missing offset in `lib/window.sh`. Test: run `SALES=... sh bin/report.sh SYD 1796256000` before and after the fix. Expected after fix: window `start=1796216400 end=1796302800`, and the total should rise to include sales in the local day. Cross-check by filtering `data/sales.tsv` with awk for SYD rows where `1796216400 <= ts < 1796302800`.
- **H2 (weak):** the sign convention is ambiguous. Offsets are given as "UTC offset", so local midnight = UTC midnight − offset. Verify against NYC (negative offset): local midnight should be later in UTC (+5h). Make sure the fix produces that.

## Open questions
- Does the store's own till use the same local-midnight definition? The reported "far below" figure is not yet compared with actual sales rows.
- The `tz_offset=` log format differs from the current `bin/report.sh`. Was the log produced by a different revision? Check `git log` for `lib/window.sh` and `bin/report.sh`.
- Whether the caller passes UTC midnight or local date. The README says the second argument is "the day given as its UTC midnight". Confirm this is still the intended contract before changing it.

## Where to look first
- `lib/window.sh:4-8`: apply `$offset` to `start`. This is the fix location.
- `bin/report.sh:9-10`: consumes the window; probably no change needed.
- `README.md:4-5`: the specification.
- `logs/report.log:1212-1214`: evidence of the bad window and total.

## Not examined
- Did not compute the true SYD total from `data/sales.tsv`. Did not read the rest of `logs/report.log` (about 139 KB; only grepped for `window`, `SYD`, `ERROR`, `offset`, `tz`, and read the first 60 lines).
- Did not check `.git` history or other stores beyond the window and sum logic.
- Did not run `bin/report.sh`. The task was investigation only, and the shell was restricted to reading files.
