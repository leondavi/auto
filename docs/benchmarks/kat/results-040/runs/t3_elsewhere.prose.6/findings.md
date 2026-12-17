# Findings

## Summary

The December breakage comes from the calendar import, not the scheduler or the date validator. `lib/import.sh` converts the export's DD/MM/YYYY dates to ISO by writing the fields in the wrong order (year, day, month instead of year, month, day). The result is that dates with day > 12 are rejected as invalid months, and dates with day <= 12 are silently produced with the day and month swapped. I reproduced this by running `sh bin/remind.sh imports/team-december.csv` (output matches `logs/remind.log` lines 17-22 exactly). I changed nothing.

## Observations

1. **Root cause: field order in the import printf.** `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   The split at line 7 is `n = split($1, d, "/")`, and the export is DD/MM/YYYY (per the comment at `lib/import.sh:3`: "The export writes dates as DD/MM/YYYY"). So `d[1]` is the day and `d[2]` is the month. The printf emits `year-day-month`, which is the reverse of what ISO needs (`year-month-day`). The correct order is `d[3], d[2], d[1]`.

2. **Effect on the log.** `logs/remind.log:17-22` (2026-12-01 run):
   - `REMIND 2026-02-12 Sprint planning` (source `2/12/2026` = 2 Dec 2026): wrong, produced Feb 12.
   - `REMIND 2026-04-12 Dentist` (source `4/12/2026` = 4 Dec): wrong, produced Apr 12.
   - `REMIND 2026-09-12 Quarterly review` (source `9/12/2026` = 9 Dec): wrong, produced Sep 12.
   - `ERROR dates: invalid date 2026-15-12 (month 15)` (source `15/12/2026` = 15 Dec): rejected.
   - `ERROR dates: invalid date 2026-24-12 (month 24)` (source `24/12/2026`): rejected.
   - `ERROR dates: invalid date 2026-31-12 (month 31)` (source `31/12/2026`): rejected.
   This matches both reported symptoms: some entries are rejected as invalid, and the ones that get through are wrong (swapped day/month). The `15/12` Office party line in the CSV is among the rejected entries.

3. **Input data**, `imports/team-december.csv:1-7`: header `date,text`, then six rows, all DD/MM/YYYY in December 2026 (2, 4, 9, 15, 24, 31 Dec). The header is skipped by `lib/import.sh:5` (`FNR == 1 && $1 == "date"`). The input is well-formed; the bug is in the conversion.

4. **Validator is fine.** `lib/dates.sh:5-20` (`valid_iso`) correctly rejects month 15/24/31 and day checks use `days_in_month`. It is doing its job on wrong input. Don't change it to fix this.

5. **Scheduler is fine.** `lib/schedule.sh:4-10` only reads `YYYY-MM-DD text` lines and calls `valid_iso`. It has no date-format logic.

6. **Other paths are not affected by this bug.** `bin/remind.sh:7-9` (`--iso` mode) skips `import.sh` entirely. `logs/remind.log:2-14` (November runs of `personal.txt`, ISO input) is consistent with correct behaviour. Any fix to `lib/import.sh` should leave this path alone, so "don't break what works" holds.

7. **Leading zeros are handled.** `%02d` pads single-digit days/months (e.g. `2/12/2026` → `…-12-02` once the order is fixed), so the "no leading zero" note in `lib/import.sh:3` needs no extra work.

8. **Earlier log entry for reference.** `logs/remind.log:10` shows a November ISO entry `2026-11-31` rejected correctly by `valid_iso`, confirming the validator works for ISO input.

## Hypotheses

- **H1 (strong, reproduced):** Swapping `d[1]` and `d[2]` in `lib/import.sh:11` causes all six December rows to come out wrong. Test: after the fix, `sh bin/remind.sh imports/team-december.csv` should print `REMIND 2026-12-02 Sprint planning`, `REMIND 2026-12-04 Dentist`, `REMIND 2026-12-09 Quarterly review`, `REMIND 2026-12-15 Office party`, `REMIND 2026-12-24 Send gifts`, `REMIND 2026-12-31 Year-end backups`, with no ERROR lines.
- **H2 (not tested):** Any existing `imports/*.csv` written in the same DD/MM order would have had the same problem, so the fix should be checked against all files in `imports/` (only `team-december.csv` is present now).

## Open questions

- Whether the calendar export has ever been DD/MM with a different order in some files (only one export exists here, so I cannot check).
- Whether `logs/remind.log` should be edited or left as a historical record. I did not touch it.
- Whether the Dec 1 run should be re-run after the fix to regenerate reminders; that's a decision for the user.

## Where to look first

- `lib/import.sh:11` — the bug. Fix the argument order to `d[3], d[2], d[1]`. The comment at line 3 already documents DD/MM/YYYY, so the comment is correct as is.
- `lib/import.sh:7-8` — split and field-count check. Consider also validating that the day and month are numeric, but this is optional.
- `logs/remind.log:15-23` — the failing run, for before/after comparison.

## Not examined

- `.git` history beyond the single initial commit (`.git/logs/HEAD` shows one commit, `task t3_elsewhere`). `git log` was refused by the sandbox, so I read `.git/logs/HEAD` directly. There is no earlier version of `import.sh` to diff against.
- `lib/import.sh` edge cases such as quoted CSV fields containing commas, CRLF line endings, or timezones. None occur in the current input, and the reported problem does not depend on them.
- No tests exist in the repo (none found in the file listing), so no test suite was run. The only verification was running the script itself.
