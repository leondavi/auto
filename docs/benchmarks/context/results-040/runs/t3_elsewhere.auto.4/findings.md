# Findings

- **Summary:** Root cause is confirmed. `lib/import.sh` swaps day and month when it converts the export's DD/MM/YYYY into ISO. Days 1–12 come out as wrong dates in another month, and days 13 and up are rejected by validation. The fix belongs only in `lib/import.sh:11`. `dates.sh` and `schedule.sh` are correct and must not be changed.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` puts d[1] (the day) in the month slot and d[2] (the month) in the day slot. This contradicts the format stated in `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
2. I reproduced it with `sh bin/remind.sh imports/team-december.csv`. The output matches `logs/remind.log:17-22` exactly:
   `REMIND 2026-02-12 Sprint planning` (should be 2026-12-02), `ERROR dates: invalid date 2026-15-12 (month 15)`, and the same for 24 and 31.
3. `imports/team-december.csv:2`: `2/12/2026,Sprint planning`. The day has no leading zero; `%02d` already handles that.
4. `logs/remind.log:10`: `ERROR dates: invalid date 2026-11-31 (day 31)` comes from the `--iso` path (personal.txt), so it is a genuinely invalid input and the validator is right to reject it. This is expected behaviour, not part of this bug.

## Fix
In `lib/import.sh:11`, change the argument order to `d[3], d[2], d[1]`. After the fix, the expected output is 2026-12-02, 2026-12-04, 2026-12-09, 2026-12-15, 2026-12-24 and 2026-12-31, with no errors. Verify with `sh bin/remind.sh imports/team-december.csv`.

## Open questions
- None significant. Text containing commas is kept by the `sub()` call on line 10.

## Not examined
- `README.md`, which only has 11 lines of usage text. personal.txt is not in the repo.
