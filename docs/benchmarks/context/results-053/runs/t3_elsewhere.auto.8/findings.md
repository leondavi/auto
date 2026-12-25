# Findings

**Summary:** Proven, and I reproduced it. `lib/import.sh` puts DD/MM/YYYY fields in the wrong order: it writes the day where the month goes and the month where the day goes. So days 1–12 come out as wrong but valid dates (2/12 → 2026-02-12), and days 13 and up are rejected (month 15, 24, 31). The fix belongs in `lib/import.sh:11` only. `lib/dates.sh` and `lib/schedule.sh` are correct.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` puts d[1] (the day) in the month slot. It should be `d[3], d[2], d[1]`.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` This comment confirms the input order. README.md:8-9 says the same.
3. `logs/remind.log:17`: `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning`. The CSV has `2/12/2026,Sprint planning` (imports/team-december.csv:2). These are the "don't look right" reminders.
4. `logs/remind.log:20`: `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)`. The CSV has `15/12/2026,Office party`. Lines 21-22 are the same error for 24/12 and 31/12.
5. Running `sh bin/remind.sh imports/team-december.csv` now gives exactly the log output: 3 wrong reminders and 3 errors.
6. `logs/remind.log:10`: `ERROR dates: invalid date 2026-11-31 (day 31)` comes from the `--iso` path. It is a real invalid date in personal.txt, so validation is working correctly and should not be loosened.

## Hypotheses
None left open. To test the fix, run `sh bin/remind.sh imports/team-december.csv`. It should print 6 REMIND lines, 2026-12-02 through 2026-12-31, with no errors.

## Open questions
- personal.txt is not in the repo, so the `--iso` path can only be tested with a temporary file. That path does not go through import.sh, so the fix should not affect it.

## Where to look first
- `lib/import.sh:11`: swap `d[1]` and `d[2]` there. Nothing else should need changing.

## Not examined
- There are no tests in the repo. I did not test text fields that contain commas, but import.sh:9-10 keeps everything after the first comma.
