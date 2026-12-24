# Findings: December calendar export gives wrong and invalid dates

## Summary
The root cause is in the CSV-to-ISO conversion in `lib/import.sh`. It reads the export's `DD/MM/YYYY` date as `MM/DD/YYYY`, so the day and month are swapped. Days 1–12 come out as valid but wrong dates, and days 13–31 come out as invalid months, which `lib/dates.sh` rejects. The ISO path (`--iso`) and the validator are not at fault.

## Observations
Most important first.

1. `lib/import.sh:11` does the swap. The export is documented as day-first (`lib/import.sh:3`, `README.md:8-9`), but the printf maps `d[1]` (day) to the day slot and `d[2]` (month) to the month slot in the wrong order: `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. Year = d[3], month should be d[2], day should be d[1]; the code uses d[1] as month and d[2] as day.

2. Confirmed by running the import step: `sh lib/import.sh imports/team-december.csv` prints
   - `2026-02-12 Sprint planning` (source `2/12/2026`, correct is 2026-12-02)
   - `2026-04-12 Dentist` (source `4/12/2026`, correct is 2026-12-04)
   - `2026-09-12 Quarterly review` (source `9/12/2026`, correct is 2026-12-09)
   - `2026-15-12 Office party` (source `15/12/2026`, correct is 2026-12-15)
   - `2026-24-12 Send gifts` (source `24/12/2026`, correct is 2026-12-24)
   - `2026-31-12 Year-end backups` (source `31/12/2026`, correct is 2026-12-31)

3. The source data is `imports/team-december.csv:2-7`, for example `2/12/2026,Sprint planning` and `15/12/2026,Office party`. The header line is `imports/team-december.csv:1` (`date,text`), which `lib/import.sh:5` skips.

4. `logs/remind.log:16-23` shows the same failure in production on 2026-12-01: three REMIND lines with wrong dates (`2026-02-12`, `2026-04-12`, `2026-09-12`) and three `ERROR dates: invalid date 2026-15-12 / 2026-24-12 / 2026-31-12` lines. The log line at `logs/remind.log:15` says the export was enabled that day.

5. The validator is correct for real ISO input. `lib/dates.sh:12-18` checks month 1–12 and day 1–days_in_month, and it rejected the bad dates as designed. `lib/schedule.sh:8` skips invalid dates, so nothing else is broken there. `bin/remind.sh:7-9` (`--iso`) bypasses import entirely, so the `--iso` path should not be affected by a fix to `lib/import.sh`.

6. Pre-existing unrelated error in the log: `logs/remind.log:10` shows `ERROR dates: invalid date 2026-11-31` from the `--iso` personal run on 2026-11-29. That is a bad entry in `personal.txt`, not part of this bug. `personal.txt` is not in the repo.

## Hypotheses
- Fix hypothesis (high confidence): change the printf in `lib/import.sh:11` to `printf "%04d-%02d-%02d %s\n", d[3], d[2], d[1], text`. Test: `sh lib/import.sh imports/team-december.csv` should print `2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`. Then `sh bin/remind.sh imports/team-december.csv` should give six REMIND lines and zero ERROR lines.
- Regression check: `sh bin/remind.sh --iso <file>` output should be unchanged for any valid ISO file, since that path does not call `import.sh`.

## Open questions
- Whether the team calendar export ever writes dates in a different format (for example `12/31/2026` or ISO) is unknown. The README says it is day-first, so the fix assumes that.
- Whether the export file has CRLF line endings or trailing whitespace was not checked. The Read output showed no visible `\r`, and the converted output looked clean, so this is probably not an issue.
- Whether any other tooling or cron job depends on the swapped output is unknown. Only `logs/remind.log` was checked.

## Where to look first
- `lib/import.sh:11`: the single line to fix. The rest of the awk script (header skip, field split, text extraction) looks correct.
- `imports/team-december.csv`: the source data. It should not be edited, since it is correct as day-first.
- `README.md:8-9`: documents the day-first format, which confirms the intended order.
- `logs/remind.log:15-23`: the production evidence and the expected corrected behavior to compare against.

## Not examined
- `.git` history: I did not look at the commit that introduced the swap, since the working tree was enough to identify the cause.
- `lib/schedule.sh` internals beyond the validation call: I read it and it only prints `REMIND` lines for valid dates, so I did not dig further.
- No test suite exists in the repo (none appeared in the file listing), so I did not look for one.
- I did not run the fix, since Task 1 forbids changing repository files.
