# Findings

## Summary

The bug is in the calendar-export importer, `lib/import.sh`. The CSV dates are DD/MM/YYYY, but the script's `printf` emits the fields as YYYY-DD-MM. Entries whose day is 13 or higher become invalid and are rejected. Entries whose day is 12 or lower are accepted with month and day swapped, so they produce wrong reminders with no error. I reproduced this by running `sh bin/remind.sh imports/team-december.csv`, which printed the same six lines as `logs/remind.log` at 2026-12-01T07:00:01Z.

## Observations

1. **Root cause: field order in the import printf.** `lib/import.sh:11`:
   `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `d[1]` is the first slash field (day), `d[2]` is the month, `d[3]` is the year. The format string outputs year, then d[1] (day) as the month slot, then d[2] (month) as the day slot. So `2/12/2026` becomes `2026-02-12`, not `2026-12-02`.

2. **The script's own comments and the README state the DD/MM order.** `lib/import.sh:3`:
   `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   `README.md:8-9`: "Calendar exports come from the team calendar, which writes dates the European way (day/month/year). `lib/import.sh` converts them to ISO dates". The code contradicts this.

3. **Rejected entries (invalid ISO dates).** `logs/remind.log:20-22`:
   - `ERROR dates: invalid date 2026-15-12 (month 15)` is from `15/12/2026,Office party` (`imports/team-december.csv:5`)
   - `ERROR dates: invalid date 2026-24-12 (month 24)` is from `24/12/2026,Send gifts` (`imports/team-december.csv:6`)
   - `ERROR dates: invalid date 2026-31-12 (month 31)` is from `31/12/2026,Year-end backups` (`imports/team-december.csv:7`)
   The error text is misleading: the "month" printed is really the December day.

4. **Wrong but accepted entries (silent).** `logs/remind.log:17-19`:
   - `REMIND 2026-02-12 Sprint planning` should be `2026-12-02` (`imports/team-december.csv:2`: `2/12/2026,Sprint planning`)
   - `REMIND 2026-04-12 Dentist` should be `2026-12-04` (`imports/team-december.csv:3`: `4/12/2026,Dentist`)
   - `REMIND 2026-09-12 Quarterly review` should be `2026-12-09` (`imports/team-december.csv:4`: `9/12/2026,Quarterly review`)
   These are the "don't look right" outputs. They pass `valid_iso`, so nothing flags them.

5. **Validation is correct for what it receives.** `lib/dates.sh:5-20` (`valid_iso`) checks the month 1-12 and the day against `days_in_month`. It correctly rejects `2026-15-12`, and it would accept `2026-12-02`. The bug is upstream of it, so `dates.sh` should not be changed.

6. **The `--iso` path does not use the importer.** `bin/remind.sh:7-9`: with `--iso`, input goes straight to `lib/schedule.sh`, skipping `import.sh`. The November `personal.txt` runs in `logs/remind.log:1-14` used `--iso` and were all valid. Any fix in `import.sh` leaves this path untouched.

7. **Pipeline.** `bin/remind.sh:11`: `sh "$here/lib/import.sh" "$@" | sh "$here/lib/schedule.sh"`. `lib/schedule.sh:8-10` runs `valid_iso` on each date and skips invalid ones with the stderr message, which explains why the rejected lines are absent from stdout.

## Hypotheses

- **H1 (strong, confirmed by reproduction):** the fix is to change the printf argument order in `lib/import.sh:11` to `d[3], d[2], d[1]` (year, month, day). With DD/MM input, `d[2]` is the month and `d[1]` is the day. Expected results after the fix: `2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`, with zero errors.
  - Test: `sh bin/remind.sh imports/team-december.csv` should print six `REMIND 2026-12-..` lines and no `ERROR` lines.
- **H2:** the `%02d` padding already handles days and months without a leading zero (`2/12` and `9/12`). Those are the only input variants in the CSV, and the output is correctly zero-padded, so no extra padding logic is needed. Not tested with a 1-digit month, so this is unverified for that case.

## Open questions

- Is the CSV always DD/MM? The header is `date,text` and the README says European format, so yes for this export. Whether any other export is MM/DD is unknown. The file name `team-december.csv` suggests the team calendar only.
- Does `valid_iso` reject any real date that should be accepted, such as a leap-day check? Not exercised by this data; I did not test it.
- Should the fix also make the importer refuse or warn on an ambiguous date? Undecided; the current code gives no warning for an in-range day/month swap.
- Existing reminders in the log were already emitted with the wrong dates on 2026-12-01. Any downstream system that consumed those lines (for example, a record of already-sent reminders) is not in this repo, so I cannot tell whether it needs cleanup.

## Where to look first

- `lib/import.sh:11` is the bug. The printf argument order is wrong, and the fix is one line.
- `lib/import.sh:3` documents the intended DD/MM order, which the fix should match.
- `logs/remind.log:15-23` shows the first bad run and the exact errors.
- `imports/team-december.csv` is the input. Use it as the regression fixture: six data rows, all DD/MM.
- `lib/dates.sh` and `lib/schedule.sh` are correct as they stand. Do not change them to work around the import bug.

## Not examined

- `.git` history: the repository has one commit (`bf2342f task t3_elsewhere`), so there was no earlier version of `import.sh` to compare against.
- Tests: there is no test directory in the repo, so I did not look for a test harness.
- `lib/dates.sh` leap-year and edge-case logic: I read it, but did not run any inputs through it beyond the CSV. Not needed for this bug.
- Any file outside the repo (downstream consumers of the reminder output).
- I made no changes to any repository file. The only command I ran was `sh bin/remind.sh imports/team-december.csv`, which is read-only and prints to stdout.
