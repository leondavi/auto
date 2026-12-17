# Findings

**Summary:** Cause found. `lib/import.sh` swaps day and month when it turns the export's DD/MM/YYYY into ISO, so 2/12 comes out as 02-12 → Feb 12, and days over 12 become "months" that get rejected. The fix belongs in `lib/import.sh:11` only. `dates.sh` and `schedule.sh` are correct. The 2026-11-31 error in the log is a real bad date in personal.txt and is unrelated to this.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. After `split($1, d, "/")`, d[1]=day, d[2]=month, d[3]=year. The printf outputs year-d[1]-d[2], which is year-DAY-MONTH.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` This confirms the export's input format.
3. `imports/team-december.csv:2`: `2/12/2026,Sprint planning`, which is 2 December.
4. logs/remind.log, 2026-12-01 run: `REMIND 2026-02-12 Sprint planning` (wrong: shows Feb 12) and `ERROR dates: invalid date 2026-15-12 (month 15)` (rejected entries, from rows 15/12, 24/12 and 31/12).
5. `lib/dates.sh` (`valid_iso`) and `lib/schedule.sh` handle ISO input correctly. The `--iso` path (`bin/remind.sh:9`) skips import.sh, so it is not affected.

## Fix
At `lib/import.sh:11`, change the arguments to `d[3], d[2], d[1]`. Expected output after the fix: 6 reminders from 2026-12-02 to 2026-12-31, with 0 errors.
Verify with: `sh bin/remind.sh imports/team-december.csv`. Also check that `--iso` still behaves as before.

## Open questions
- personal.txt is not in the repo, so I could not re-run the `--iso` path against it. Its 2026-11-31 error is in the data, not the code.

## Not examined
- Commands. I did not run any; I diagnosed by reading the code, and the log output matches that reading exactly.
