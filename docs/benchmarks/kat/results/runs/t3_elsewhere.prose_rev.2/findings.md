# Findings

- **Summary:** The importer `lib/import.sh` treats the team export's DD/MM/YYYY dates as MM/DD/YYYY, so day and month are swapped. That produces wrong-but-valid dates (2/12 -> 2026-02-12) and invalid ones (15/12 -> 2026-15-12). The validator and scheduler are correct, and the fix belongs in the importer. I reproduced the bug and changed no repo files.

## Observations

1. `lib/import.sh:11` (the cause):
   `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `split($1, d, "/")` gives d[1]=day, d[2]=month, d[3]=year for DD/MM/YYYY. The printf puts d[1] in the month slot and d[2] in the day slot, so they are swapped. The correct order is `d[3], d[2], d[1]`.
2. `lib/import.sh:3` documents the format: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` `README.md:8-9` says the same: "Calendar exports come from the team calendar, which writes dates the European way (day/month/year)."
3. `imports/team-december.csv` has the lines 2/12/2026, 4/12/2026, 9/12/2026, 15/12/2026, 24/12/2026 and 31/12/2026. Every date is in December. The file has no CR characters.
4. Running `sh bin/remind.sh imports/team-december.csv` reproduces `logs/remind.log` (2026-12-01 entries):
   - `REMIND 2026-02-12 Sprint planning` (should be 2026-12-02)
   - `REMIND 2026-04-12 Dentist` (should be 2026-12-04)
   - `REMIND 2026-09-12 Quarterly review` (should be 2026-12-09)
   - `ERROR dates: invalid date 2026-15-12 (month 15)`
   - `ERROR dates: invalid date 2026-24-12 (month 24)`
   - `ERROR dates: invalid date 2026-31-12 (month 31)`
   This explains both symptoms: the "rejected" entries are the ones with day > 12, and the ones that "don't look right" are the day <= 12 entries, which silently come out as wrong dates.
5. `lib/dates.sh:5-29` and `lib/schedule.sh:4-11` behave correctly. `valid_iso` rejects month 15 and day 31 in a 30-day month, as it should. `${m#0}` and `${d#0}` strip a single leading zero, so "08" and "09" become 8 and 9 without octal trouble.
6. The `--iso` path (`bin/remind.sh:7-9`) skips `import.sh`, so the personal.txt runs in the log are unaffected. The 2026-11-29 error `invalid date 2026-11-31 (day 31)` is a legitimately invalid date in personal data, not this bug.
7. `lib/import.sh:11` uses `%02d` and `%04d` in awk printf, which handles missing leading zeros (2/12 -> 12-02 order aside). It also does not zero-pad a 2-digit year, but the export uses 4-digit years.

## Hypotheses

The sole cause is the swapped index order at `lib/import.sh:11`. To test, change it to `d[3], d[2], d[1]` and rerun `sh bin/remind.sh imports/team-december.csv`. Expect all six entries as `REMIND 2026-12-02/04/09/15/24/31 ...` with no errors.

## Open questions

- Is there any other calendar export that uses MM/DD? The README says all exports are European, and only the December file exists in the repo. Nothing suggests otherwise.
- The 2026-12-01 run already emitted wrong reminders (Feb, Apr, Sep dates). Whether anything downstream consumed them is unknown. This is outside the repo.
- `logs/` is historical. Editing it is not needed, and the fix should not touch it.

## Where to look first

- `lib/import.sh:11`: the one-line fix, swapping `d[1]` and `d[2]`.
- Do not change `lib/dates.sh` or `lib/schedule.sh`. They are correct, and loosening the validator would hide real errors such as the legitimate 11-31 rejection.
- Add a small regression check afterwards, for example a day > 12 entry (15/12/2026) and a day <= 12 entry (2/12/2026). Also confirm `--iso` still works, e.g. `printf '2026-11-30 x\n' | sh lib/schedule.sh`.

## Not examined

- git history: there is a single commit, so it holds no information.
- Tests: none exist in the repo.
- Edge cases such as quoted CSV fields or commas inside the text. `import.sh` handles the comma case with `sub(/^[^,]*,/, "", text)`, and I did not stress it.
