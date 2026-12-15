# Findings: December calendar export reminders

## Summary

The bug is in the calendar import, not in validation or scheduling. `lib/import.sh` reads the export's day/month fields in the wrong order when it builds the ISO date, so every day/month pair is swapped. Dates whose day is 13 or higher become invalid months (the "rejected" entries); the rest validate but land on the wrong date (the "don't look right" entries). I reproduced this by running the pipeline: 3 reminders out, 3 errors, matching `logs/remind.log` line 20-22.

## Observations

1. **Wrong field order in the ISO conversion (root cause).** `lib/import.sh:11`:
   `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `d[1]` is the day and `d[2]` the month (per the header comment and the README), so the output should be `d[3], d[2], d[1]` (YYYY-MM-DD). As written it emits YYYY-DD-MM.

2. **Input format is DD/MM/YYYY, as documented.** `lib/import.sh:3`:
   `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   `README.md:8-9` says the same ("writes dates the European way (day/month/year)"). The CSV agrees, e.g. `imports/team-december.csv:2`: `2/12/2026,Sprint planning` (2 Dec 2026).

3. **Mapping of the six export rows (reproduced by `sh bin/remind.sh imports/team-december.csv`):**

   | CSV date | Current output | Correct ISO |
   |---|---|---|
   | 2/12/2026 Sprint planning | REMIND 2026-02-12 (wrong) | 2026-12-02 |
   | 4/12/2026 Dentist | REMIND 2026-04-12 (wrong) | 2026-12-04 |
   | 9/12/2026 Quarterly review | REMIND 2026-09-12 (wrong) | 2026-12-09 |
   | 15/12/2026 Office party | ERROR month 15 | 2026-12-15 |
   | 24/12/2026 Send gifts | ERROR month 24 | 2026-12-24 |
   | 31/12/2026 Year-end backups | ERROR month 31 | 2026-12-31 |

   The three "invalid" entries are exactly the ones whose day is >12. The log at `logs/remind.log:20-22` shows the same three errors (`2026-15-12`, `2026-24-12`, `2026-31-12`), and `logs/remind.log:17-19` shows the three swapped dates.

4. **Validator is behaving correctly.** `lib/dates.sh:11`: `  m=${m#0}; d=${d#0}` and the month check at `lib/dates.sh:12` reject month 15/24/31 as designed. Validation is not the bug; it is correctly rejecting garbage produced upstream. Fixing the validator would hide the bug, not fix it.

5. **Scheduling passes ISO dates through unchanged.** `lib/schedule.sh:8-9` only checks and prints. Nothing there needs changing.

6. **The `--iso` path is not affected.** `bin/remind.sh:7-9` sends `--iso` input straight to `lib/schedule.sh`, bypassing `import.sh`. The pre-December entries in `logs/remind.log:1-14` (`personal.txt`, ISO format) came through this path and were fine apart from one bad source date (`2026-11-31`, `logs/remind.log:10`), which is an input problem in `personal.txt`, not this bug. So a fix confined to `lib/import.sh` should not change those results.

7. **Calendar export was switched on 2026-12-01** (`logs/remind.log:15-16`), which is when the bad output started. Earlier runs did not use `import.sh`.

## Hypotheses

- **H1 (strong, reproduced):** swapping `d[1]`/`d[2]` in `lib/import.sh:11` explains all six rows. Test: change the printf argument order to `d[3], d[2], d[1]` and rerun `sh bin/remind.sh imports/team-december.csv`. Expected: six `REMIND 2026-12-xx` lines, 0 errors (2026-12-02, 12-04, 12-09, 12-15, 12-24, 12-31 are all valid).
- **H2 (not tested):** the tests/regression: after the fix, `sh bin/remind.sh --iso <file>` output for ISO inputs should be unchanged. Test by running the `--iso` path before and after.
- **H3 (not tested):** the fix should keep zero-padded and non-padded inputs working (`%02d` in awk converts strings to numbers, so `2/12/2026` and `02/12/2026` should both map to `2026-12-02`). Test with a row like `02/12/2026,...`.

## Open questions

- Is `personal.txt` (referenced in the log) still present? It does not exist in this repository (not in the file listing), so I could not check its contents. The `2026-11-31` error in the log predates this bug.
- Is there a test suite? I did not find one in the file listing (no test directory).
- Whether the calendar export is ever expected to contain ISO dates or other formats; nothing in the repo suggests so.

## Where to look first

1. `lib/import.sh:11` — the single line that needs its argument order fixed (day and month swapped). This is the fix location.
2. `lib/import.sh:3` and `README.md:8-9` — confirm the DD/MM/YYYY assumption before changing anything.
3. `imports/team-december.csv` — the six test rows; use as the regression input.
4. `logs/remind.log:15-23` — the December run, for the before-state to compare against.

Do not change `lib/dates.sh`: its validation is correct, and loosening it would hide the bug.

## Not examined

- `.git` history beyond the single commit `4fe6650 task t3_elsewhere`: no earlier version of `import.sh` to diff against, so I cannot say when the order changed.
- `personal.txt` (missing from the repo; see Open questions).
- Other files under `.git/objects`: not relevant to the logic.
- No files were modified. The only file I created is this one. I ran `sh bin/remind.sh imports/team-december.csv` once to reproduce; it is read-only.
