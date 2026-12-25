# Findings

## Summary
The root cause is in the calendar importer: `lib/import.sh` reads the export's `DD/MM/YYYY` dates as if they were `MM/DD/YYYY`, so day and month are swapped before the ISO conversion. Entries whose day is 12 or below come out as wrong but valid dates (silent), and entries whose day is 13 or above come out with the month field out of range and are rejected. The fix belongs in `lib/import.sh`, not in `dates.sh` or `schedule.sh`.

## Observations (most important first)

1. **The swap is in the import printf.** `lib/import.sh:7` splits the field as `n = split($1, d, "/")`, so `d[1]` = day, `d[2]` = month, `d[3]` = year. Line 11 then writes them in the wrong order:
   `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   ISO order needs year, month, day, i.e. `d[3], d[2], d[1]`.

2. **The file header documents the format, and the code contradicts it.** `lib/import.sh:3`:
   `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   The input `imports/team-december.csv` uses this format, e.g. line 2: `2/12/2026,Sprint planning` (2 Dec 2026). The README (`README.md:8`) also says calendar exports are day/month/year.

3. **Log evidence of the swap.** `logs/remind.log`, run of 2026-12-01:
   - line 17: `REMIND 2026-02-12 Sprint planning` (source `2/12/2026` = 2 Dec; output has month 02)
   - line 18: `REMIND 2026-04-12 Dentist` (source `4/12/2026` = 4 Dec)
   - line 19: `REMIND 2026-09-12 Quarterly review` (source `9/12/2026` = 9 Dec)
   - line 20: `ERROR dates: invalid date 2026-15-12 (month 15)` (source `15/12/2026`)
   - line 21: `ERROR dates: invalid date 2026-24-12 (month 24)` (source `24/12/2026`)
   - line 22: `ERROR dates: invalid date 2026-31-12 (month 31)` (source `31/12/2026`)
   The three "accepted" lines are the "don't look right" symptom: they pass validation because day 12 or less is valid as a month. The three rejected ones are the "invalid date" symptom.

4. **Expected output after the fix** (derived from the CSV, not yet run):
   - `2/12/2026` → `2026-12-02`
   - `4/12/2026` → `2026-12-04`
   - `9/12/2026` → `2026-12-09`
   - `15/12/2026` → `2026-12-15`
   - `24/12/2026` → `2026-12-24`
   - `31/12/2026` → `2026-12-31`

5. **Validation is fine as is.** `lib/dates.sh:5-20` (`valid_iso`) correctly rejects month > 12 and day > days-in-month, and `lib/schedule.sh:4-10` only prints dates that pass. The errors in the log are the correct behaviour for bad input. Neither file needs changing for this bug.

6. **The `--iso` path does not use the importer.** `bin/remind.sh:7-9` pipes `"$@"` straight into `lib/schedule.sh` when `--iso` is given, bypassing `lib/import.sh`. So a fix confined to `import.sh:11` cannot affect the personal `--iso` reminders (log lines 2-14, e.g. `REMIND 2026-11-30 Renew passport`). Check this when verifying.

7. **Earlier log lines show the `--iso` path working.** `logs/remind.log` lines 1-14 (2026-11-27 to 2026-11-30) show `sh bin/remind.sh --iso personal.txt` producing valid reminders and one expected `ERROR dates: invalid date 2026-11-31 (day 31)` on line 10. This is the baseline to keep unchanged. Note `personal.txt` is not in the repo (file list has only `imports/team-december.csv`), so the baseline cannot be re-run here.

## Hypotheses
- **H1 (main):** Swapping `d[1]` and `d[2]` in `lib/import.sh:11` fixes all six December entries. Test: run `sh bin/remind.sh imports/team-december.csv` after the change and check the six dates above; run `sh bin/remind.sh --iso <some ISO file>` to confirm the ISO path is unchanged.
- **H2 (not checked):** The CSV might contain CRLF line endings or trailing spaces. A Grep for `\r`, `\s,`, `,\s` and trailing whitespace in `imports/team-december.csv` found no matches, so this seems unlikely. A stray `\r` would otherwise end up in the `text` field.

## Open questions
- Whether the team calendar export might also produce ISO or `MM/DD` dates in some other export. Only one sample file exists here, so this cannot be settled from the repo.
- Whether there are other consumers of `import.sh` output. None were found in the file list, but the repo has no tests either.
- Git history for `lib/import.sh`: `git log` was refused by the sandbox (requires approval), so I could not check whether this line was changed recently. The log file (`logs/remind.log`) shows the import first ran on 2026-12-01, which is consistent with a recent change, but that is not confirmed.

## Where to look first
1. `lib/import.sh:11` — the swapped argument order in `printf`. This is the fix location.
2. `lib/import.sh:3` — the comment that states the DD/MM/YYYY format. Keep it; it is correct.
3. `logs/remind.log:17-22` — the observed symptom in the run from 2026-12-01.
4. `imports/team-december.csv:2-7` — the six input rows to check against after the fix.

## Not examined
- `.git` history and objects: `git log` was refused as needing approval, so I did not inspect the diff that introduced `import.sh:11`.
- `README.md` beyond lines 1-12: the rest was not needed for the cause.
- `lib/dates.sh:27` (leap-year logic): the logic looks right and no leap-year date is involved in this bug, so I did not go further.
- Running the scripts: I did not execute them. Commands were limited to reading files, and the expected outputs above are derived by hand from the code and the CSV.
