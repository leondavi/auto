# Findings: December calendar export produces wrong and invalid dates

**Summary:** The root cause is a day/month swap in the calendar import step. `lib/import.sh` reads the export's DD/MM/YYYY dates but writes them out as YYYY-MM-DD with the day and month fields swapped. That explains both symptoms: entries whose day is 12 or less come out as valid but wrong dates (month and day exchanged), and entries whose day is 13 or more get a "month" above 12 and are rejected. I reproduced this by running the script; no files were changed.

## Observations

1. **Root cause: field order in the import printf** (`lib/import.sh:11`)
   Quoted line:
   `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `split($1, d, "/")` (line 7) puts the export's fields in order: `d[1]` = day, `d[2]` = month, `d[3]` = year. The printf writes `d[1]` into the month slot and `d[2]` into the day slot, so the output is `YYYY-DD-MM`. The header comment on line 3 says the export is DD/MM/YYYY, so the intended output is `d[3], d[2], d[1]`.

2. **Reproduced: the run output matches the log** (`logs/remind.log`, lines 16-23, run 2026-12-01)
   Running `sh bin/remind.sh imports/team-december.csv` now prints:
   ```
   REMIND 2026-02-12 Sprint planning
   REMIND 2026-04-12 Dentist
   REMIND 2026-09-12 Quarterly review
   ERROR dates: invalid date 2026-15-12 (month 15)
   ERROR dates: invalid date 2026-24-12 (month 24)
   ERROR dates: invalid date 2026-31-12 (month 31)
   ```
   Source rows (`imports/team-december.csv`, lines 2-7):
   - `2/12/2026,Sprint planning` should be 2026-12-02 (got 2026-02-12, wrong)
   - `4/12/2026,Dentist` should be 2026-12-04 (got 2026-04-12, wrong)
   - `9/12/2026,Quarterly review` should be 2026-12-09 (got 2026-09-12, wrong)
   - `15/12/2026,Office party` should be 2026-12-15 (rejected as month 15)
   - `24/12/2026,Send gifts` should be 2026-12-24 (rejected as month 24)
   - `31/12/2026,Year-end backups` should be 2026-12-31 (rejected as month 31)
   This matches the report: "rejected as invalid dates" and "the ones that do come out don't look right".

3. **The validator is correct and should not change** (`lib/dates.sh:12`, `lib/dates.sh:16`)
   `if [ "$m" -lt 1 ] || [ "$m" -gt 12 ]; then` and `if [ "$d" -lt 1 ] || [ "$d" -gt "$max" ]; then` correctly reject the swapped values. The bug is upstream of validation, so the fix belongs in `lib/import.sh`.

4. **The ISO path does not go through the import step** (`bin/remind.sh:7-9`, `lib/schedule.sh:4-10`)
   `--iso` input goes straight to `lib/schedule.sh`, which only validates and formats. Changing `lib/import.sh` cannot affect `--iso` runs, such as the `personal.txt` runs in the log (lines 1-14). That is the "don't break what works" boundary.

5. **Zero-padded days and months are handled by `printf`** (`lib/import.sh:11`)
   awk converts `"09"` to the number 9 (not octal), so `%02d` pads correctly for both `9/12` and `09/12`. The fix only needs to reorder the arguments. I did not run this on a zero-padded input (see Open questions).

## Hypotheses

- **H1 (strong, consistent with the evidence):** swapping `d[1]` and `d[2]` in `lib/import.sh:11` is the whole fix. Test: change the argument order to `d[3], d[2], d[1]`, then run `sh bin/remind.sh imports/team-december.csv`. Expected output: `REMIND 2026-12-02 Sprint planning`, `REMIND 2026-12-04 Dentist`, `REMIND 2026-12-09 Quarterly review`, `REMIND 2026-12-15 Office party`, `REMIND 2026-12-24 Send gifts`, `REMIND 2026-12-31 Year-end backups`, with no errors.
- **H2 (regression check):** `sh bin/remind.sh --iso <file>` output should be unchanged after the fix. A useful test is to save the output before and after on a file with valid ISO lines and check it is identical.

## Open questions

- Does the export ever contain a two-digit day with a leading zero (for example `02/12/2026`) or a space after the comma? My reading is that awk handles the zero-padded case, but I did not test it. A test input with mixed formats would settle it.
- `logs/remind.log` line 10 (`2026-11-29`) reports `invalid date 2026-11-31` from the `--iso` run on `personal.txt`. `personal.txt` is not in the repo, and this is probably correct behaviour (November has 30 days, so the input was bad), not part of this bug. It is not from the import step.
- Are the `2026-12-01` log entries the only runs that used the export? The log ends there, so I do not know whether the bad reminders were already delivered.

## Where to look first

1. `lib/import.sh:11`: the field order in the printf. This is the fix location.
2. `lib/import.sh:3`: the comment that states the input is DD/MM/YYYY. Use it as the spec when fixing.
3. `imports/team-december.csv`: the six December rows, to use as a regression fixture.
4. `logs/remind.log:15-23`: the 2026-12-01 run, showing the wrong and rejected dates.

## Not examined

- **`git log` / git history:** the command was refused (needs approval), so I did not check whether `lib/import.sh` changed recently or in which commit. The log entry "team calendar export enabled" (`logs/remind.log:15`) suggests the import path is new, but I did not confirm that.
- **`personal.txt`:** not in the repo, so I did not check its contents.
- **`README.md` claim that the export is DD/MM/YYYY:** I took it as written. The December rows only make sense as day-first (`15/12`, `24/12`, `31/12`), so it is consistent with the data.
- **Testing the fix:** I did not edit any file, as the task required, so the H1 test is untested.
