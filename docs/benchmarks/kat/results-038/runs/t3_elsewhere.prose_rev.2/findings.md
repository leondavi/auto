# Findings

**Summary:** The cause is in `lib/import.sh`. It converts the export's DD/MM/YYYY dates as if they were MM/DD/YYYY, so day and month are swapped. Dates with day > 12 are rejected as invalid, and the rest become the wrong date. `lib/dates.sh` and `lib/schedule.sh` behave correctly. I did not run anything or change any file.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   - The second field is printed as the month and the first as the day. The export is day/month/year, so d[1] is the day and d[2] is the month. The order should be d[3], d[2], d[1].
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   - The comment states the correct format, so the code contradicts its own comment. `README.md:8-9` says the same ("the European way (day/month/year)").
3. `imports/team-december.csv:2-7` has `2/12/2026,Sprint planning` through `31/12/2026,Year-end backups`.
   - These are all December dates written day first.
4. `logs/remind.log:17-22` shows the effect on 2026-12-01:
   - Day <= 12 gives a wrong date: `REMIND 2026-02-12 Sprint planning` (should be 2026-12-02), `REMIND 2026-04-12 Dentist` and `REMIND 2026-09-12 Quarterly review`. These are the "don't look right" outputs.
   - Day > 12 gives an error: `ERROR dates: invalid date 2026-15-12 (month 15)`, then the same for `2026-24-12` and `2026-31-12`.
   - The log ends with `done: 3 reminders, 3 errors`.
5. `lib/dates.sh:5-20` (`valid_iso`) rejects `2026-15-12` correctly, and `days_in_month` at lines 23-29 is fine.
   - The log at line 10 shows it correctly rejecting `2026-11-31` on 2026-11-29. That run used `--iso` input and is correct behavior to preserve.
6. `lib/schedule.sh:6-10` only splits on the first space, validates, and prints `REMIND`. It does not need changes.
7. `bin/remind.sh:7-12`: the `--iso` path (`cat "$@" | sh lib/schedule.sh`) bypasses `import.sh`.
   - The personal ISO entries worked before 2026-12-01 and must stay untouched. Only the CSV path goes through `import.sh`.

## Hypotheses
- The fix is to change the printf argument order on `lib/import.sh:11` to `d[3], d[2], d[1]`.
- To test, run `sh bin/remind.sh imports/team-december.csv`. Expected output is 6 reminders, 0 errors, dated 2026-12-02, 04, 09, 15, 24 and 31.
- Also run `sh bin/remind.sh --iso <file>` with a few ISO lines to confirm nothing changed.
- Both checks are untested; I ran nothing.

## Open questions
- Does any other CSV export use MM/DD? README says the team calendar is DD/MM, and only `imports/team-december.csv` exists, so I assume not.
- Are the wrong reminders from 2026-12-01 (02-12, 04-12, 09-12) already acted on or stored anywhere? The log is the only record I saw.

## Where to look first
- `lib/import.sh:11`: the one-line root cause.
- `logs/remind.log:15-23`: the evidence, if you want to check it.

## Not examined
- `.git` history: only one commit (`f623a29`).
- I did not run any scripts, since reading the code was enough to find the cause. There is no `repro.sh` and no tests in the repo.
- Edge cases in `import.sh`, such as CRLF line endings or quoted commas in text. The input has none.
