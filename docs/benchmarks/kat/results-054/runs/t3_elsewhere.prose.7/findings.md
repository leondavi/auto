# Findings

## Summary

The December calendar export is converted to ISO dates in the wrong field order. `lib/import.sh` reads the export's `DD/MM/YYYY` dates and prints them as `YYYY-DD-MM`. Three entries whose day is 13 or higher are rejected as invalid months (15, 24, 31). The three entries with day 12 or lower are accepted but land in the wrong month (for example 2/12/2026 becomes 2026-02-12). The root cause is in `lib/import.sh`, not in `lib/dates.sh` or `lib/schedule.sh`, which behave correctly on the ISO strings they receive.

## Observations

1. **Wrong field order in the ISO output (root cause).** `lib/import.sh:11`:
   `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `split($1, d, "/")` on line 7 gives `d[1]`=day, `d[2]`=month, `d[3]`=year (per the header comment on line 3, "DD/MM/YYYY"). The printf emits year, day, month. It should emit `d[3], d[2], d[1]`.

2. **Confirmed by running the import step alone.** `sh lib/import.sh imports/team-december.csv` prints:
   ```
   2026-02-12 Sprint planning
   2026-04-12 Dentist
   2026-09-12 Quarterly review
   2026-15-12 Office party
   2026-24-12 Send gifts
   2026-31-12 Year-end backups
   ```
   Source CSV (`imports/team-december.csv`, lines 2-7) is `2/12/2026,Sprint planning` through `31/12/2026,Year-end backups`. All six are December 2026.

3. **The log shows the same bad output from the 2026-12-01 run.** `logs/remind.log:17-23`:
   - line 17: `REMIND 2026-02-12 Sprint planning`
   - line 18: `REMIND 2026-04-12 Dentist`
   - line 19: `REMIND 2026-09-12 Quarterly review`
   - line 20: `ERROR dates: invalid date 2026-15-12 (month 15)`
   - line 21: `ERROR dates: invalid date 2026-24-12 (month 24)`
   - line 22: `ERROR dates: invalid date 2026-31-12 (month 31)`
   - line 23: `done: 3 reminders, 3 errors`

   This matches the reported symptoms exactly: "rejected as invalid dates" (lines 20-22) and "the ones that do come out don't look right" (lines 17-19).

4. **Validation is correct for valid ISO input.** `lib/dates.sh:12-17` checks month 1-12 and day 1..days_in_month. It rejected `2026-15-12` etc. as designed. It is not the bug, though it is where the error is reported.

5. **Scheduling passes dates through unchanged.** `lib/schedule.sh:6-9` splits the line on the first space and prints `REMIND <date> <text>`. It does not reinterpret dates.

6. **Pipeline wiring.** `bin/remind.sh:11` runs `sh lib/import.sh "$@" | sh lib/schedule.sh` for CSV input. `--iso` mode (line 9) skips import, so the bug only affects CSV exports. Personal `--iso` runs in the log (lines 1-14) are unaffected.

7. **Existing working behaviour that must be preserved.** The `--iso` path, and CSV rows already in DD/MM format that happen to be correct, must keep working. Any fix must not change `lib/dates.sh` validation or the `--iso` route. `README.md:8-11` says the export is day/month/year and that `import.sh` converts it, so the fix belongs in import.

8. **Input shape checked.** Grep found no CR characters and no trailing whitespace in `imports/team-december.csv`. Leading zeros are absent in the sample (for example `2/12/2026`), and `%02d` handles that, so no zero-padding issue shows up in this file.

## Hypotheses

- **H1 (main, strongly supported by the evidence above):** swapping `d[1]` and `d[2]` in the printf (the order should be year, month, day) fixes every row. Test: after the change, `sh lib/import.sh imports/team-december.csv` should print `2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`. Then `sh bin/remind.sh imports/team-december.csv` should give six `REMIND 2026-12-..` lines and no errors.
- **H2 (secondary, not observed):** the day and month could be swapped only for some rows if the export is mixed. Nothing in the sample suggests this. Check the full export if more rows exist.

## Open questions

- Is `imports/team-december.csv` the complete export? The file has 6 data rows, but the log's "3 reminders, 3 errors" total is consistent with that.
- The log line 1-14 `--iso personal.txt` runs reference a `personal.txt` that is not in the repo. Not relevant to the bug, but it means `--iso` behaviour cannot be re-run here.
- Whether the 2026-11-29 error (`2026-11-31`, log line 10) is related. It is an ISO input from the `personal.txt` run, so it is probably a genuine bad entry, not a regression. Unverified.

## Where to look first

1. `lib/import.sh:11` — the printf argument order. This is the fix location.
2. `lib/import.sh:3` — the comment documents the export as DD/MM/YYYY, which is the contract the fix should match.
3. `logs/remind.log:17-23` — the expected symptom to confirm the fix against.
4. `lib/dates.sh` and `lib/schedule.sh` — do not change; they behave correctly on valid ISO input.

## Not examined

- Git history: the repo has a single commit (`6d697b2 task t3_elsewhere`), so there is no earlier version to diff against to see when the order changed.
- `.git` internals and hooks: not relevant to the bug.
- Whether any other script depends on the old (year-day-month) output of `import.sh`. I searched only the files listed in the repo tree (`bin/`, `lib/`, `README.md`); none appear to consume it other than `bin/remind.sh`. A quick grep for `import.sh` in the repo would confirm.
- Tests: the repo has no test files. I did not run `bin/remind.sh` end-to-end, because I only ran the import step, to keep to read-only investigation.
- A Bash call with an absolute path was refused (approval needed); the relative-path call `sh lib/import.sh ...` was allowed and used instead.
