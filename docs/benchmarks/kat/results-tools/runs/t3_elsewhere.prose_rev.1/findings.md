# Findings

**Summary:** The bug is in `lib/import.sh`, not in the date validator. The importer treats the export's DD/MM/YYYY dates as MM/DD/YYYY, so day and month are swapped. Days above 12 are then rejected as invalid months, and days of 12 or less come out as the wrong date. I did not run anything; this is from reading the code, the CSV and the log.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `d[1]` is the first field, which is the day in the export. It is printed in the month slot. `d[2]`, the month, is printed in the day slot.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` The intended format is documented, and the code contradicts it. `README.md:8-9` says the same ("day/month/year").
3. `imports/team-december.csv:2-7` has these dates: `2/12/2026`, `4/12/2026`, `9/12/2026`, `15/12/2026`, `24/12/2026`, `31/12/2026`. All are clearly December, with the day first.
4. `logs/remind.log:17-22` shows the symptom on 2026-12-01:
   - `REMIND 2026-02-12 Sprint planning`, `REMIND 2026-04-12 Dentist` and `REMIND 2026-09-12 Quarterly review` are wrong dates (Feb, Apr and Sep instead of 2, 4 and 9 Dec). They pass validation, so they are the "don't look right" output.
   - `ERROR dates: invalid date 2026-15-12 (month 15)`, `2026-24-12 (month 24)` and `2026-31-12 (month 31)` are the rejected entries.
5. `lib/dates.sh` looks correct (`lib/dates.sh:10-18`). The `${m#0}` and `${d#0}` stripping and `days_in_month` are fine. The 2026-11-31 error at `logs/remind.log:10` was a real invalid date in `personal.txt`, from the `--iso` path.
6. `bin/remind.sh:9` and `bin/remind.sh:11` show two paths. `--iso` input goes straight to `lib/schedule.sh`. Only CSV input goes through `lib/import.sh`. The `--iso` path worked before 12-01, so it must not change.
7. `lib/schedule.sh:8-9`: `if valid_iso "$date"; then printf 'REMIND %s %s\n' ...`. It only validates and prints, and has no bug.

## Hypotheses
The cause is the swapped argument order at `lib/import.sh:11`. The fix is to print `d[3], d[2], d[1]`, which is year, month, day.

To test, run `sh bin/remind.sh imports/team-december.csv`. The expected output is `REMIND 2026-12-02 Sprint planning`, `2026-12-04`, `2026-12-09`, `2026-12-15`, `2026-12-24` and `2026-12-31`, with no errors. Then run `sh bin/remind.sh --iso <file>` on an ISO file to confirm that path is unchanged.

## Open questions
- Whether other exports exist or are planned that really use MM/DD. I found only this one CSV, and the README says the team calendar is always day/month.
- Whether the log's wrong entries were ever acted on. The log only shows output, so I can't tell.
- `lib/import.sh:6-12` splits on `,` with awk. `text` is rebuilt from `$0`, so commas in the text survive. I didn't test quoted CSV fields, which are outside this report.

## Where to look first
- `lib/import.sh:11`, the one-line fix.
- `lib/dates.sh` and `lib/schedule.sh` need no change. Don't "fix" the validator, because the rejections were correct for the swapped input.

## Not examined
- The git history, which has a single commit.
- Other CSV edge cases such as CRLF line endings and quoted fields. The task is about the day/month swap.
- `repro.sh`. It does not exist in the repo.
- I did not run any scripts, so the expected output above is untested.
