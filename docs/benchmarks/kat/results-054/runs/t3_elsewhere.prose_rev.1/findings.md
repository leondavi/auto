# Findings

**Summary:** The importer treats the team export's DD/MM/YYYY dates as MM/DD/YYYY, so it swaps day and month. That makes days above 12 fail as "invalid month", and the other days come out as the wrong date. The fix is one line in `lib/import.sh`. I read the code and the log but did not run anything.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `d[1]` is the day (the export is DD/MM/YYYY) but is printed in the month slot, and `d[2]` is the month but is printed in the day slot.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   The code contradicts its own comment. `README.md:8-9` says the same: "writes dates the European way (day/month/year)".
3. `imports/team-december.csv:2-7` has `2/12/2026`, `4/12/2026`, `9/12/2026`, `15/12/2026`, `24/12/2026` and `31/12/2026`. All are December, so the month is always 12 and the first field is the day.
4. `logs/remind.log:17-19` shows the wrong output for the days that happen to be ≤12:
   - `REMIND 2026-02-12 Sprint planning` (should be 2026-12-02)
   - `REMIND 2026-04-12 Dentist` (should be 2026-12-04)
   - `REMIND 2026-09-12 Quarterly review` (should be 2026-12-09)

   These are valid dates but in the wrong month, which is why they "don't look right".
5. `logs/remind.log:20-22` shows the rejected entries:
   - `ERROR dates: invalid date 2026-15-12 (month 15)`
   - `ERROR dates: invalid date 2026-24-12 (month 24)`
   - `ERROR dates: invalid date 2026-31-12 (month 31)`

   These are the days 15, 24 and 31, put in the month slot. The validator `lib/dates.sh:12-13` is behaving correctly.
6. `lib/dates.sh` and `lib/schedule.sh` look correct. `valid_iso` rejected `2026-11-31` correctly in the `--iso` run (`logs/remind.log:10`). That path doesn't go through `import.sh`, so it works today and must not change.
7. `bin/remind.sh:9` (the `--iso` branch) skips `import.sh` entirely. Only the CSV branch at `bin/remind.sh:11` is affected.

## Hypotheses
The fix is to swap the arguments in `lib/import.sh:11` to `d[3], d[2], d[1]`. To test it, run `sh bin/remind.sh imports/team-december.csv`. It should print 6 reminders, from 2026-12-02 to 2026-12-31, with no errors. Then run `sh bin/remind.sh --iso <file>` and confirm that output hasn't changed.

Check `awk` behaviour: `%02d` with a string like "02" or "2" works in awk, so leading-zero variants are fine.

## Open questions
- Whether other exports exist or are planned that use MM/DD. The README says the team calendar is always DD/MM, and there is only one CSV, so I assume not.
- `import.sh` doesn't check the year field or trim whitespace or CR. The current CSV doesn't need that, so it is out of scope.

## Where to look first
- `lib/import.sh:11`: the one-line fix.
- `README.md`: no change needed, since it already documents DD/MM.

## Not examined
- `.git` history: there is only one commit, so it can't tell us anything.
- Running the scripts, which I skipped because the log and code agree.
- Edge cases such as quoted CSV fields with commas in the text. `import.sh:10` handles the text with `sub`, and it works for the current data.
