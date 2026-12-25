# Findings

- **Summary:** The report ignores store timezone offsets: every store's "day" is the UTC day. This is not a rounding problem. The fix belongs in `lib/window.sh`.

## Observations
1. `lib/window.sh:4` reads the offset: `  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")`
   It then never uses it. Lines 6-7 are `  start=$2` and `  end=$(( $2 + 86400 ))`. So the window is UTC midnight to UTC midnight, whatever the store.
2. `bin/report.sh:2` says: `# Total sales for one store and one day (the day given as its UTC midnight).`
   `README.md:4` says: `A store's day runs from its local midnight to the next one; data/stores.tsv has each store's offset from UTC in seconds.` The code doesn't do this.
3. `data/stores.tsv` (tab-separated): `SYD 39600`, `LON 0`, `NYC -18000`. The offsets are seconds east of UTC, so local midnight in UTC is `day - offset`.
4. Reproduction: `sh bin/report.sh SYD 1796256000` (2026-12-03 00:00 UTC) prints `window store=SYD start=1796256000 end=1796342400` and `SYD 2106.81`.
   With the correct window (start=1796216400, end=1796302800, which is day-39600 to day-39600+86400) the same data gives 2192.90 over 48 rows. I checked this with an awk one-liner on `data/sales.tsv`.
   So the current output is about 86 too low. The UTC window drops SYD's first 11 local hours of the day and includes 11 hours of the next day.
5. `logs/report.log:1212`: `window store=SYD start=1796256000 end=1796342400 tz_offset=39600`
   `logs/report.log:1214`: `SYD rows=48 total=141236.17`
   The logged window is the UTC day even though the offset is known. The log's total (141236.17) does not match what this repo produces (2106.81), and I did not work out why. See open questions.
6. `logs/report.log:1654` shows NYC with `tz_offset=-18000` and the same UTC window, so NYC is also wrong. LON (offset 0) is correct by accident.
7. `lib/sum.sh:2-4` carries `# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.` and `awk '{ s += $1 } END { printf "%.2f\n", s }'`.
   The log has `WARN  sum     float drift 0.000477 in partial (rounded at end)` (line 13). That is a red herring: the drift is under a cent. Rounding at the end is fine for this data.

## Hypotheses
- Cause (high confidence): `day_window` doesn't apply the offset. Fix: `start=$(( $2 - offset ))` and `end=$(( start + 86400 ))`.
  Test: `sh bin/report.sh SYD 1796256000` should print 2192.90. LON should stay unchanged. NYC should shift by +18000, so its window starts at 1796274000.
- DST: offsets are fixed seconds in stores.tsv, so there's nothing to handle, but Sydney is on DST in December. The fixed 39600 matches that.

## Open questions
- Why the log total (141236.17, rows=48) differs so much from the local repro (2106.81). The log may come from a different data set, or the amounts may be in different units. I didn't investigate.
- `window.sh:5` defaults a missing store to offset 0 (`: "${offset:=0}"`). It's unclear whether an unknown store should fail instead.
- I did not run the other stores or other days against the till.

## Where to look first
- `lib/window.sh` (lines 4-8): the one-line fix.
- `bin/report.sh`: the header comment and the window log line, if you want the log to show the offset.

## Not examined
- `lib/sum.sh` rounding: the drift is below a cent, so I judged it irrelevant to this bug.
- The rest of `logs/report.log` (139 KB): I only searched for SYD, NYC and window lines.
- Git history: there is one commit.
