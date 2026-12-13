# Findings: December calendar reminders

## Summary

The calendar import swaps month and day. `lib/import.sh` reads the export's DD/MM/YYYY dates but prints them as YYYY-MM-DD with the day and month in the wrong positions, so `2/12/2026` becomes `2026-02-12` instead of `2026-12-02`. Entries with a day above 12 (15, 24, 31) then produce an impossible "month" and are rejected by the validator. The bug is in the import step only; the validator and scheduler are correct.

## Observations

1. **Root cause: field order in the import printf.** `lib/import.sh:11`:
   `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `d[1]` is the day and `d[2]` is the month (the comment on `lib/import.sh:3` and `README.md:8-9` say the export is day/month/year). The output order should be year, month, day, i.e. `d[3], d[2], d[1]`. The current order emits year, day, month.

2. **Log confirms the swap.** `logs/remind.log:17-19` (run at 2026-12-01T07:00:01Z on `imports/team-december.csv`):
   - `REMIND 2026-02-12 Sprint planning` (CSV `2/12/2026`, should be 2026-12-02)
   - `REMIND 2026-04-12 Dentist` (CSV `4/12/2026`, should be 2026-12-04)
   - `REMIND 2026-09-12 Quarterly review` (CSV `9/12/2026`, should be 2026-12-09)

   These are the "don't look right" ones: they are emitted with the wrong month.

3. **The rejected entries are the same bug.** `logs/remind.log:20-22`:
   - `ERROR dates: invalid date 2026-15-12 (month 15)` (CSV `15/12/2026`, Office party)
   - `ERROR dates: invalid date 2026-24-12 (month 24)` (CSV `24/12/2026`, Send gifts)
   - `ERROR dates: invalid date 2026-31-12 (month 31)` (CSV `31/12/2026`, Year-end backups)

   Those dates are valid; the validator is correctly rejecting the mangled ISO string. Expected correct output for the whole CSV: `2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`.

4. **Validator is correct.** `lib/dates.sh:5-20` (`valid_iso`) checks month 1-12 and day against `days_in_month` (`lib/dates.sh:23-29`), and the error messages match the log format exactly. Nothing to change there. Note `lib/dates.sh:11` strips leading zeros with `m=${m#0}`, which is fine for the inputs seen.

5. **Scheduler is a passthrough.** `lib/schedule.sh:6-9` splits on the first space and prints `REMIND <date> <text>` for valid dates. No problem found.

6. **Entry point routes calendar exports through import.** `bin/remind.sh:11`: `  sh "$here/lib/import.sh" "$@" | sh "$here/lib/schedule.sh"`. The `--iso` branch (`bin/remind.sh:9`) skips import entirely, so the personal `--iso` runs in the log (`logs/remind.log:2-14`) are not affected by this bug.

7. **Other dates in the CSV are fine.** `imports/team-december.csv:2-7` uses unpadded day/month (`2/12/2026`, `15/12/2026`, etc.). `%02d` handles the unpadded values, so padding is not the problem; only the order is.

## Hypotheses

- **H1 (strong, consistent with all evidence):** Swapping `d[1]` and `d[2]` in `lib/import.sh:11` causes every observed wrong and rejected date. Test: change the printf to `d[3], d[2], d[1]` and run `sh bin/remind.sh imports/team-december.csv`. Expected output is the six REMIND lines listed in Observation 3, with no ERROR lines. Check also that `sh bin/remind.sh --iso personal.txt` output is unchanged (the file is not in the repo; the log shows it previously gave `REMIND 2026-11-27 Pay rent` and `REMIND 2026-11-30 Renew passport`).
- **H2 (unlikely):** A CRLF or trailing-whitespace issue in the export could affect `$2`/`text`. Nothing in `imports/team-december.csv` suggests this, so it is low priority.

## Open questions

- Whether any other consumer depends on the current (wrong) output order of `lib/import.sh`. Only `bin/remind.sh` calls it in the files I looked at. A quick `ls`/search of the repo for other callers would settle it.
- Whether the earlier run before the export was enabled (2026-11-29, `logs/remind.log:10`, `ERROR dates: invalid date 2026-11-31 (day 31)`) is a separate problem. That line comes from `--iso personal.txt`, which contains an actual invalid date (Nov has 30 days), so it is correct behaviour and unrelated to the export.

## Where to look first

1. `lib/import.sh:11` — the printf argument order. This is where the fix belongs.
2. `lib/import.sh:3` and `README.md:8-9` — document the DD/MM/YYYY input format, confirming which field is the day and which is the month.
3. `logs/remind.log:15-23` — the 2026-12-01 run that shows the symptoms.

## Not examined

- Git history (`git log`/`git show` on `lib/import.sh`): I only saw the single commit `3cddb9b task t3_elsewhere`, and I did not check whether the import line changed recently. Not run because git commands were not in the allowed list for this run.
- `personal.txt` (referenced by the log, not present in the repo). Not needed, since the `--iso` path does not use `import.sh`.
- No commands were executed; the hypothesis has not been run against the script. The conclusion rests on reading the code and matching it against the log.
