# Findings

- **Summary:** The bug is in `lib/import.sh`: it treats the export's DD/MM/YYYY dates as MM/DD/YYYY, so day and month are swapped. The validator (`lib/dates.sh`) and the scheduler are correct and correctly reject the swapped output. I changed no repo files.

## Observations

1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   Fields are `d[1]`=day, `d[2]`=month, `d[3]`=year (the export is DD/MM/YYYY), but the line emits d[1] as month and d[2] as day. The comment at `lib/import.sh:3` says: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` The README says the same (day/month/year).
2. Reproduced with `sh lib/import.sh imports/team-december.csv`:
   ```
   2026-02-12 Sprint planning     (should be 2026-12-02)
   2026-04-12 Dentist             (should be 2026-12-04)
   2026-09-12 Quarterly review    (should be 2026-12-09)
   2026-15-12 Office party        (should be 2026-12-15)
   2026-24-12 Send gifts          (should be 2026-12-24)
   2026-31-12 Year-end backups    (should be 2026-12-31)
   ```
   The first three are "the ones that do come out and don't look right": they swap into valid but wrong dates (Feb/Apr/Sep). The last three are rejected as invalid because the month is > 12. This matches `logs/remind.log` on 2026-12-01: `REMIND 2026-02-12 Sprint planning` and `ERROR dates: invalid date 2026-15-12 (month 15)`.
3. `bin/remind.sh:11` — `  sh "$here/lib/import.sh" "$@" | sh "$here/lib/schedule.sh"` is the only path using import.sh. The `--iso` path (`bin/remind.sh:9`, `cat "$@" | sh "$here/lib/schedule.sh"`) bypasses import.sh entirely, so it is unaffected. The personal.txt runs of 11-27..11-30 in the log all used `--iso`.
4. `lib/dates.sh:5-20` (`valid_iso`) and `days_in_month` (`:23-29`) look correct. The 2026-11-31 error on 11-29 in the log is a legitimate rejection of a bad personal.txt entry (November has 30 days), not related to this bug.
5. `lib/schedule.sh:8` — `  if valid_iso "$date"; then` only prints valid dates and skips others silently on stdout. The error goes to stderr from dates.sh.
6. `imports/team-december.csv` has a header `date,text` (skipped by `lib/import.sh:5`), and dates like `2/12/2026` without leading zeros. The `%02d` formatting handles that.

## Hypotheses

The fix is to swap the arguments in `lib/import.sh:11` to `d[3], d[2], d[1]`. Test: run `sh lib/import.sh imports/team-december.csv` and expect `2026-12-02 ... 2026-12-31`. Then `sh bin/remind.sh imports/team-december.csv` should give 6 REMIND lines and 0 errors. Check that `sh bin/remind.sh --iso <file>` output is unchanged.

## Open questions

- Whether any other CSV exports (not just `imports/team-december.csv`) exist elsewhere that use a different format, e.g. an MM/DD variant. Only one file is in `imports/`, and the README says all team exports are day/month/year.
- `personal.txt` (referenced in the log) is not in the repo, so I couldn't see the 11-31 entry. It is likely the user's own data error and not in scope.
- The `%04d` on d[3] assumes 4-digit years. 2-digit years aren't present in the data.

## Where to look first

- `lib/import.sh:11` — the one-line argument order fix.
- `lib/dates.sh` and `lib/schedule.sh` need no change; don't "fix" the validator.

## Not examined

- Git history (only one commit).
- Locale or awk-portability concerns: the awk fix is plain field reordering.
- No `repro.sh` exists in the repo.
