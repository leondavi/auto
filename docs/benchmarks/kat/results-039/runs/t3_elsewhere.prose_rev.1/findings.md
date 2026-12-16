# Findings

- **Summary:** The bug is in `lib/import.sh`, not in the date validator. It treats the export's DD/MM/YYYY dates as MM/DD/YYYY, so day and month are swapped. I reproduced it. The fix belongs in the one `printf` line in `lib/import.sh`.

## Observations
1. `lib/import.sh:11` (the cause):
   `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `split($1, d, "/")` on line 7 gives d[1]=day, d[2]=month, d[3]=year for DD/MM/YYYY. The printf emits year, d[1], d[2], so it writes year-DAY-MONTH.
2. `lib/import.sh:3` and `README.md:8-9` both say the export is DD/MM/YYYY (day/month/year, European). The code contradicts its own comment.
3. `imports/team-december.csv` has days above 12 (15/12, 24/12, 31/12). Those become months 15, 24 and 31, which `valid_iso` rejects. This explains the "invalid dates" errors.
4. The entries that "come out" are wrong too. For example `2/12/2026,Sprint planning` becomes `REMIND 2026-02-12 Sprint planning`, but it should be 2026-12-02. 4/12 becomes 2026-04-12 and 9/12 becomes 2026-09-12. These are silently wrong dates (February, April, September), because the day happens to be 12 or less. This matches the report that the output "doesn't look right either".
5. `logs/remind.log:17-22` shows the same output on 2026-12-01 (the first run of the CSV import). It shows `REMIND 2026-02-12 Sprint planning` and `ERROR dates: invalid date 2026-15-12 (month 15)`. The log ends with "done: 3 reminders, 3 errors".
6. I ran `sh bin/remind.sh imports/team-december.csv`. It gives the same wrong output as the log, so the bug reproduces locally.
7. `lib/dates.sh` (`valid_iso`, `days_in_month`) looks correct. The old `--iso` runs of `personal.txt` in the log (11-27 to 11-30) work. The one error there, 2026-11-31, is a genuinely invalid date and is correctly rejected. `lib/schedule.sh` only validates and prints. `bin/remind.sh:7-9` sends `--iso` input straight to schedule.sh and skips import.sh, so the bug only affects the CSV path.

## Hypotheses
- The fix is to change `lib/import.sh:11` to `d[3], d[2], d[1]`. After that, 2/12/2026 should give 2026-12-02 and 31/12/2026 should give 2026-12-31, with no errors. To test it, run `sh bin/remind.sh imports/team-december.csv` and expect 6 REMIND lines (12-02, 12-04, 12-09, 12-15, 12-24, 12-31) and no errors. Also run `--iso` on a small file to check that path is unchanged.

## Open questions
- Is any other export ever MM/DD? The README says only the team calendar exports exist, and it is DD/MM. I found no other source.
- Should the import also validate or skip malformed dates (non-numeric parts, a 2-digit year)? The CSV doesn't need this. It is out of scope unless wanted.
- The log mentions `personal.txt`, but that file isn't in the repo. I did not need it.

## Where to look first
- `lib/import.sh:11` is the one-line fix.
- `bin/remind.sh` only to confirm that the `--iso` path bypasses import.sh, so it can't regress.

## Not examined
- `.git` history (one commit only, "task t3_elsewhere").
- A `%02d` printf quirk in other awk implementations. Day and month values like "08" or "09" are not in the CSV. The awk `%d` conversion of string "08" is decimal, so it is probably fine, but I didn't test it.
- I did not change any repo file.
