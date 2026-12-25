# Findings

**Summary:** Proven cause: `lib/import.sh` swaps day and month when it converts DD/MM/YYYY to ISO. The fix goes on one line, `lib/import.sh:11`. `dates.sh` and `schedule.sh` work correctly and should not be changed.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` prints d[1] (the day) where the month belongs. The comment at `lib/import.sh:3` says: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
2. Reproduced it with `sh bin/remind.sh imports/team-december.csv`. The output matches `logs/remind.log:17-22`:
   - `REMIND 2026-02-12 Sprint planning`: wrong. It should be 2026-12-02. This is the "don't look right" part of the report.
   - `ERROR dates: invalid date 2026-15-12 (month 15)`: the same for 24/12 and 31/12. This is the "rejected as invalid" part.
3. `logs/remind.log:10`: `ERROR dates: invalid date 2026-11-31 (day 31)` is from the `--iso personal.txt` path on 11-29, before the export was switched on. That entry really is an invalid date, so validation is doing its job there. It is not part of this bug. Don't loosen `valid_iso`.
4. `lib/schedule.sh` and `lib/dates.sh` take ISO input as given. The `--iso` path (`bin/remind.sh:9`) does not use import.sh, so the fix won't affect it.

## Fix
In `lib/import.sh:11`, change the arguments to `d[3], d[2], d[1]`. After the fix, check that `sh bin/remind.sh imports/team-december.csv` prints 2026-12-02, 12-04, 12-09, 12-15, 12-24 and 12-31 with no errors. `%02d` already pads single-digit days and months.

## Open questions
- `personal.txt` isn't in the repo, so the `--iso` path can't be re-run. It doesn't go through the changed code anyway.

## Not examined
Nothing else is relevant. The repo has only these 4 scripts, the CSV and the log.
