# Findings: December calendar reminders

- **Summary:** The root cause is in `lib/import.sh`, which swaps day and month when it converts the team calendar's DD/MM/YYYY dates to ISO YYYY-MM-DD. Every December entry therefore comes out as `2026-<day>-12`. Days 1–12 produce a wrong but valid-looking date (for example 2/12 becomes 2026-02-12). Days 13–31 are rejected as "invalid date (month N)". `dates.sh` and `schedule.sh` behave correctly on the input they receive. The fix belongs in `lib/import.sh`, line 11.

## Observations

1. **The swap is in `lib/import.sh:11`:**
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   The split on `/` gives `d[1]`=day, `d[2]`=month, `d[3]`=year. The format should emit `d[3]`, `d[2]`, `d[1]` (year, month, day). The header comment at `lib/import.sh:3` says the export is DD/MM/YYYY, so the intent is clear.

2. **The log matches the swap exactly** (`logs/remind.log:17-22`):
   - `REMIND 2026-02-12 Sprint planning` (CSV `2/12/2026`: day 2, month 12)
   - `REMIND 2026-04-12 Dentist` (CSV `4/12/2026`)
   - `REMIND 2026-09-12 Quarterly review` (CSV `9/12/2026`)
   - `ERROR dates: invalid date 2026-15-12 (month 15)` (CSV `15/12/2026`, "Office party")
   - `ERROR dates: invalid date 2026-24-12 (month 24)` (CSV `24/12/2026`, "Send gifts")
   - `ERROR dates: invalid date 2026-31-12 (month 31)` (CSV `31/12/2026`, "Year-end backups")
   - `2026-12-01T07:00:01Z done: 3 reminders, 3 errors`

3. **The input file** (`imports/team-december.csv:1-7`) is a header `date,text` followed by six rows, all in D/M/YYYY form with no zero padding. Rows 2–4 are 2/12, 4/12 and 9/12. Rows 5–7 are 15/12, 24/12 and 31/12. The file has no CRLF or quoting issues that I could see. Any text containing a comma would break the `$1`/`sub` split, but none of these rows does.

4. **The fix is a one-line change.** Swapping `d[1]` and `d[2]` in that format gives 2026-12-02, 2026-12-04, 2026-12-09, 2026-12-15, 2026-12-24 and 2026-12-31, with zero errors. The day and month are zero-padded by `%02d`, so unpadded input is handled.

5. **Other stages look correct.** `lib/dates.sh:5-20` (`valid_iso`) strips the leading zero from month and day before the range checks, and `days_in_month` at `lib/dates.sh:23-29` handles leap years. `lib/schedule.sh:8-10` prints only valid dates. `bin/remind.sh:7-11` routes `--iso` input straight to `schedule.sh` and calendar CSVs through `import.sh` first. The `logs/remind.log:2-14` entries for `personal.txt` (all `--iso`) show the non-import path working, including the genuine `2026-11-31` error on line 10.

6. **Other entries in the log are not bugs.** `logs/remind.log:10` (`2026-11-31`) comes from `personal.txt`, an ISO input file that really contains an invalid date. It is not part of this problem. Leave it alone.

## Hypotheses

- **H1 (strong, consistent with all log lines):** the day/month swap in `lib/import.sh:11`. Test: after changing the format, run `sh bin/remind.sh imports/team-december.csv` and expect six `REMIND 2026-12-xx` lines and `0 errors`. Also run `sh lib/import.sh imports/team-december.csv` and check the ISO output directly.
- The `--iso` path should be unaffected. Check with `sh bin/remind.sh --iso personal.txt`. That file is not in the repo (it wasn't in the Glob listing), so the run in the log cannot be reproduced exactly here. Its output is recorded at `logs/remind.log:2-14` and should be unchanged.

## Open questions

- Is `personal.txt` present in the work directory? It was not in the file listing. I did not try to find it.
- Does anything else read `import.sh` output, or does any CSV source use MM/DD/YYYY? The README says the team calendar is European, and the import comment agrees, so I assumed DD/MM for every export. Any other calendar source would need its own check.
- Is the existing log entry `2026-11-29` (ERROR for `2026-11-31`) a separate, pre-existing issue? It comes from the ISO path and may be real bad data.

## Where to look first

- `lib/import.sh:11`: the printf argument order. This is the fix.
- `lib/import.sh:3`: the comment that states the input is DD/MM/YYYY, which confirms the intended order.
- `imports/team-december.csv`: the six December rows, to use as the test input.
- `logs/remind.log:15-23`: the December run and its symptoms, to confirm the fix afterwards.

## Not examined

- `lib/schedule.sh` and `lib/dates.sh` were read in full and look correct, so I did not dig further.
- `.git` history: there is only one commit (`a0b5ac4 task t3_elsewhere`), so there was no earlier version to compare against.
- No tests exist in the repo (none appeared in the file listing), so I did not look for a test suite.
- I did not run any commands. Everything above comes from reading the files and checking the log lines by hand against the CSV rows. I did not execute the scripts, because shell execution was not part of the allowed commands for this task.
