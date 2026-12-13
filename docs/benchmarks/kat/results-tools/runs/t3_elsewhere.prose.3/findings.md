# Findings: December calendar reminders

## Summary

The root cause is in the calendar-export converter `lib/import.sh`, not in the validator or the scheduler. Its `printf` writes the day and month fields in the wrong order (it emits `YYYY-DD-MM`), so every export date is swapped. Days of 12 or less come out as valid but wrong dates, and days of 13 or more come out as "invalid month" errors. I reproduced this by running the pipeline on `imports/team-december.csv`.

## Observations

1. **The swap is in the printf (main cause).** `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `split($1, d, "/")` on `DD/MM/YYYY` gives `d[1]`=day, `d[2]`=month, `d[3]`=year. The printf emits year, then day, then month, which is ISO-shaped but in the wrong slot order. The correct order is `d[3], d[2], d[1]`.

2. **Reproduced output of the import step** (`sh lib/import.sh imports/team-december.csv`):
   ```
   2026-02-12 Sprint planning      (input 2/12/2026  -> should be 2026-12-02)
   2026-04-12 Dentist              (input 4/12/2026  -> should be 2026-12-04)
   2026-09-12 Quarterly review     (input 9/12/2026  -> should be 2026-12-09)
   2026-15-12 Office party         (input 15/12/2026 -> should be 2026-12-15)
   2026-24-12 Send gifts           (input 24/12/2026 -> should be 2026-12-24)
   2026-31-12 Year-end backups     (input 31/12/2026 -> should be 2026-12-31)
   ```

3. **Matches the log exactly.** `logs/remind.log:17-22` shows the same outputs from the 2026-12-01 run (`REMIND 2026-02-12 Sprint planning`, `ERROR dates: invalid date 2026-15-12 (month 15)`, `... 2026-24-12 (month 24)`, `... 2026-31-12 (month 31)`). Those are the three rejected entries and the three "don't look right" entries the report describes.

4. **The validator is working correctly.** `lib/dates.sh:12-18` correctly rejects month 15/24/31 for a `YYYY-MM-DD` input. The bad data is produced upstream, so do not change the validator. It is the right guard and it catches the bug.

5. **The `--iso` path does not use the import step.** `bin/remind.sh:7-9` sends `--iso` input straight to `lib/schedule.sh`, skipping `lib/import.sh`. Existing ISO-format runs (`logs/remind.log:1-14`, `personal.txt`) are therefore not affected by a fix to `import.sh`. This matters for "don't break what works".

6. **Only the export path is broken.** `bin/remind.sh:11` routes CSV exports through `lib/import.sh`. The README (`README.md:8-10`) states the export is DD/MM/YYYY, which the code comment also says (`lib/import.sh:3`). So the intended contract is DD/MM, and the printf is the only place that violates it.

7. **Other things in import.sh are fine.** It skips the header (`lib/import.sh:5`), handles unpadded day/month via `%02d` (so `2/12` becomes `02`), and keeps the text after the first comma (`lib/import.sh:9-10`). Those lines need no change for this bug.

## Hypotheses

- **H1 (strong, confirmed by reproduction):** `lib/import.sh:11` has the day/month arguments in the wrong order. Fix: `printf "%04d-%02d-%02d %s\n", d[3], d[2], d[1], text`.
  - Test: after the change, `sh lib/import.sh imports/team-december.csv` should print `2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`. Then `sh bin/remind.sh imports/team-december.csv` should give six REMIND lines and zero errors.
- **H2 (not a bug, but worth noting):** `lib/schedule.sh` and `lib/dates.sh` do not need changes. Their output looks correct once the input is correct.

## Open questions

- Did the export ever contain DD/MM dates with a year other than 2026, or with a leading-zero-stripped month that mattered? Only the six lines in `imports/team-december.csv` were checked.
- The log says `personal.txt` was used with `--iso` (`logs/remind.log:1`). That file is not in the repository. I could not check whether it is correct or whether it passes through `import.sh` anywhere.
- Is there any other consumer of `lib/import.sh` output that expects the wrong (YYYY-DD-MM) order and would break? I searched only the files in this repo; there is one commit and no other callers were found.

## Where to look first

1. `lib/import.sh:11`: the printf argument order. This is the fix location.
2. `logs/remind.log:15-23`: the 2026-12-01 run that shows the symptoms.
3. `imports/team-december.csv`: the six input dates for a regression test.
4. `bin/remind.sh:7-11`: confirms the `--iso` path bypasses the bug.

## Not examined

- `.git` history beyond the single commit (`acf01ae task t3_elsewhere`). Not needed for the cause.
- The contents of `personal.txt` (not in the repo).
- `lib/schedule.sh` beyond reading it. It was read in full and has no defect for this bug.
- No files in the repository were modified. The reproduction commands were read-only (stdout only).
