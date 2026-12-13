# Findings

**Summary:** The cause is in `lib/import.sh`. It treats the export's DD/MM/YYYY dates as MM/DD/YYYY, so day and month are swapped. Days of 13 or more become an impossible month and are rejected. Days of 12 or less become a valid but wrong date. The validator and scheduler are fine.

## Observations
1. `lib/import.sh:4`: the comment on this line says the export format is DD/MM/YYYY.
   - Quote: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
2. `lib/import.sh:11` is the bug. `d[1]` is the day in the export, but it is printed in the month slot.
   - Quote: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   - It should be `d[3], d[2], d[1]`.
3. `logs/remind.log:17-22` shows the effect on `imports/team-december.csv`:
   - `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning` (the input was 2/12/2026, which is 2 Dec)
   - `2026-12-01T07:00:01Z REMIND 2026-04-12 Dentist`
   - `2026-12-01T07:00:01Z REMIND 2026-09-12 Quarterly review`
   - `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)`
   - The same error appears for `2026-24-12` and `2026-31-12`.
   - The "don't look right" outputs are the first three. They are valid dates, but in the wrong month (Feb, Apr and Sep instead of Dec).
4. `imports/team-december.csv:2-7` has the input. Dates are unpadded D/M/YYYY, for example `2/12/2026,Sprint planning` and `31/12/2026,Year-end backups`. The `%02d` in the printf already pads them.
5. `lib/dates.sh:5-20` (`valid_iso`) is correct for ISO input. The `${m#0}` and `${d#0}` handling is fine. The log at line 10 shows it rejected 2026-11-31 correctly for the `--iso` path. `lib/schedule.sh:8` just calls it.
6. `bin/remind.sh:7-12` has two paths:
   - `--iso` skips `import.sh`. It is the path that worked before 12-01 and is unaffected.
   - Without `--iso`, input goes through `import.sh`. Only this path is broken.
7. `README.md:8-10` also states the export is day/month/year, so the code contradicts the documented format.

## Hypotheses
Swapped indices in `lib/import.sh:11` is the cause. I haven't run the fix, because I may not change files. To test it, change the line to `d[3], d[2], d[1]` and run `sh bin/remind.sh imports/team-december.csv`. The expected output is six `REMIND 2026-12-DD ...` lines (02, 04, 09, 15, 24, 31) and no errors on stderr. Then run `sh bin/remind.sh --iso <file>` to confirm it behaves the same as before.

## Open questions
- Does any other consumer or older export use MM/DD? The repo shows none. The log only shows `--iso personal.txt` runs before 12-01, and `personal.txt` isn't in the repo.
- The December log is 2026-12-01 only. Runs for 12-02 through 12-13 are not logged, so I can't tell whether the cron job kept running.
- `remind.log` has "done: N reminders, M errors" lines. Nothing in the repo writes them, so the logging wrapper is outside the repo.

## Where to look first
- `lib/import.sh:11`: the one-line fix.
- `bin/remind.sh`: only to confirm the `--iso` path stays unchanged.

## Not examined
- `.git` history beyond the single commit, because the repo has one commit.
- CRLF line endings or quoted commas in real exports. The awk `-F','` splits naively, but the sample CSV has neither. Text with commas is preserved by the `sub()` on line 10.
- I did not run any scripts. I only read the files.
