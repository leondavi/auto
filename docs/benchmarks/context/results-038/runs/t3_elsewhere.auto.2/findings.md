# Findings

**Summary:** Root cause proven: `lib/import.sh` swaps day and month when turning DD/MM/YYYY into ISO. The fix belongs in import.sh line 11 only. `lib/dates.sh` is correct and should not be changed.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. d[1] is the day and d[2] is the month (the comment at `lib/import.sh:3` says: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`), so the output is YYYY-DD-MM.
2. Running `sh bin/remind.sh imports/team-december.csv` gives the same result as the log: `REMIND 2026-02-12 Sprint planning`, `2026-04-12 Dentist`, `2026-09-12 Quarterly review` (wrong: these should be 2026-12-02, 12-04, 12-09), and errors `invalid date 2026-15-12 (month 15)`, `2026-24-12`, `2026-31-12`. This also matches `logs/remind.log:17-22`.
3. `imports/team-december.csv:2` — `2/12/2026,Sprint planning`. The CSV is plain DD/MM.
4. `logs/remind.log:10` — `ERROR dates: invalid date 2026-11-31 (day 31)`. This comes from the `--iso personal.txt` path. It is a genuinely invalid date, so the validator is right to reject it. It is **not** part of this bug. Keep that behavior.

## Hypotheses
None needed. Fix: `d[3], d[2], d[1]`. To test: rerun the command above. Expected output is 6 REMIND lines, 2026-12-02 … 2026-12-31, with no errors.

## Open questions
- `personal.txt` is not in the repo, so I could not rerun the `--iso` path. It doesn't use import.sh, so the fix won't touch it.
- import.sh splits on every comma, so text containing commas still survives (because of `sub` on `$0`). The CSV has no quoted fields. Not a concern now.

## Where to look first
- `lib/import.sh:11`: the single-line fix.

## Not examined
README.md (not needed). There are no tests in the repo.
