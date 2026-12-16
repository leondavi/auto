# Findings

**Summary:** The December calendar import converts DD/MM/YYYY to ISO by swapping day and month. `lib/import.sh:11` emits `year-day-month` instead of `year-month-day`. That produces the rejected entries (month 15, 24, 31) and the wrong-but-valid ones (Feb 12, Apr 12, Sep 12 instead of Dec 2, Dec 4, Dec 9). The fix belongs in `lib/import.sh`; the validator and the `--iso` path are not at fault.

## Observations

1. **Root cause: day and month swapped in the ISO output.**
   `lib/import.sh:11`:
   `    printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `split($1, d, "/")` gives `d[1]`=day, `d[2]`=month, `d[3]`=year (the header comment on line 3 and README line 8-9 confirm the export is DD/MM/YYYY). The format string should put month (`d[2]`) before day (`d[1]`).

2. **Evidence in the log.** `logs/remind.log`, run at 2026-12-01T07:00:01Z:
   - `...REMIND 2026-02-12 Sprint planning` (source `imports/team-december.csv:2`: `2/12/2026,Sprint planning`, which should be 2026-12-02)
   - `...REMIND 2026-04-12 Dentist` (source line 3: `4/12/2026,Dentist`, should be 2026-12-04)
   - `...REMIND 2026-09-12 Quarterly review` (source line 4: `9/12/2026,Quarterly review`, should be 2026-12-09)
   - `...ERROR dates: invalid date 2026-15-12 (month 15)` (source line 5: `15/12/2026,Office party`)
   - `...ERROR dates: invalid date 2026-24-12 (month 24)` (source line 6: `24/12/2026,Send gifts`)
   - `...ERROR dates: invalid date 2026-31-12 (month 31)` (source line 7: `31/12/2026,Year-end backups`)
   
   The 15, 24 and 31 entries are rejected because the month slot gets the day value. The 2, 4 and 9 entries pass validation with the wrong month. This matches the report ("rejected as invalid" and "don't look right").

3. **Validator is correct.** `lib/dates.sh:5-20` (`valid_iso`) correctly rejects month > 12 and day > days-in-month. It is also what produces the `ERROR dates:` lines. It should not change.

4. **Pipeline.** `bin/remind.sh:11` runs `lib/import.sh "$@" | lib/schedule.sh` for CSV input. `lib/schedule.sh:8-10` validates each line and skips invalid ones silently (only the `ERROR` from `valid_iso` shows on stderr). So bad rows are dropped, and good-looking wrong rows are printed as REMIND lines.

5. **The `--iso` path is separate.** `bin/remind.sh:7-9` skips `import.sh` entirely. It reads ISO lines straight into `schedule.sh`. Earlier log lines (2026-11-27 to 11-30) are from `--iso personal.txt`, which is correct ISO input and does not go through the buggy code. Fixing `import.sh` leaves this path untouched.

6. **Earlier successful behaviour to keep.** The log shows the `--iso` runs working before 2026-12-01 (e.g. `2026-11-30T07:00:02Z REMIND 2026-11-30 Renew passport`). Those must still pass after the fix.

## Hypotheses

- **H1 (strong, consistent with all evidence):** Swapping `d[1]` and `d[2]` in `lib/import.sh:11` fixes all six December rows. Test: after the change, `sh bin/remind.sh imports/team-december.csv` should print `REMIND 2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`, with no ERROR lines.
- **H2 (minor, untested):** Rows with whitespace or CRLF line endings might leave stray `\r` or spaces in `d[3]`. `printf "%04d"` may or may not handle this. Test by checking the output for a CRLF copy of the CSV. This is not the reported bug.

## Open questions

- Whether the team calendar ever exports ISO or US-style dates (the log only shows the DD/MM/YYYY case). The code assumes DD/MM/YYYY always.
- Whether `import.sh` should also validate day/month ranges itself. It currently emits any numbers and relies on `schedule.sh` to reject them. Choice left to the fixer.
- Whether anything else (e.g. `personal.txt`, not present in the repo) depends on the current output. No such file was found.

## Where to look first

1. `lib/import.sh:11` — the printf argument order. This is the fix location.
2. `imports/team-december.csv` — the six December rows, to use as a test input.
3. `logs/remind.log` (2026-12-01 run, lines 15-23) — expected vs. actual output.
4. `lib/dates.sh:5-20` — confirm validator behaviour; do not change it.

## Not examined

- `.git` history: I did not check `git log -p` for when `import.sh` changed. The single commit `c1c5581 task t3_elsewhere` gives no earlier context.
- Did not execute any script (only read files), so H1 is inferred from the code and log, not run.
- `lib/schedule.sh` and `lib/dates.sh` were read but not stress-tested with edge cases (leap days, empty files, CRLF).
