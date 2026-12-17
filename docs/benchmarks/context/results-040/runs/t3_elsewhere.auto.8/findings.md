# Findings

**Summary:** The day and month are swapped in `lib/import.sh` when it converts DD/MM/YYYY to ISO. Days 1–12 come out as wrong dates (for example 2/12 becomes 2026-02-12), and days 13 and up are rejected as "month 15/24/31". The fix belongs in `lib/import.sh:11` only. `lib/dates.sh` and `lib/schedule.sh` are correct.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` — d[1] is the day and d[2] is the month (from `split($1, d, "/")` on DD/MM/YYYY), so the output is YYYY-DD-MM.
2. `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` README.md:8-9 agrees ("day/month/year").
3. `logs/remind.log` (run of 2026-12-01) shows both symptoms: `REMIND 2026-02-12 Sprint planning` (the CSV has `2/12/2026`) and `ERROR dates: invalid date 2026-15-12 (month 15)` (the CSV has `15/12/2026`). Same for 24/12 and 31/12.
4. `lib/dates.sh:5-29` (valid_iso / days_in_month) correctly rejected the swapped dates. Do not change it.
5. `logs/remind.log` 2026-11-29: `ERROR dates: invalid date 2026-11-31 (day 31)` comes from the `--iso personal.txt` path. Nov 31 really is invalid, so this is expected behaviour, not part of this bug.

## Hypotheses
- Fix: change line 11 to `d[3], d[2], d[1]`. `%02d` already pads single digits.
- Test: run `sh bin/remind.sh imports/team-december.csv`. It should print 6 REMIND lines: 2026-12-02, 12-04, 12-09, 12-15, 12-24, 12-31.

## Open questions
- `personal.txt` (the `--iso` input) is not in the repo, so the `--iso` path can't be re-run end to end. It doesn't go through import.sh, so this fix doesn't touch it.
- import.sh splits on `,` but keeps the full text after the first comma (line 10), so text with commas is fine. Quoted CSV fields are not handled, which is not relevant here.

## Where to look first
- `lib/import.sh` — the only file that needs to change.

## Not examined
- I didn't run any scripts: the code and the log were conclusive.
