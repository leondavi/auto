# Findings

**Summary:** Root cause found and reproduced. `lib/import.sh` swaps day and month when converting the DD/MM/YYYY export to ISO, so 15/12 becomes month 15 (rejected), and 2/12 becomes 2026-02-12 (accepted but wrong — the "don't look right" part). The fix belongs in `lib/import.sh:11`, not in the validator.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` — after `split($1, d, "/")` on `DD/MM/YYYY`, d[1]=day, d[2]=month, d[3]=year. So it prints YYYY-DD-MM. It should be `d[3], d[2], d[1]`.
2. `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` (README.md:8-9 says the same.) Confirms the intended order.
3. Reproduced with `sh bin/remind.sh imports/team-december.csv`; output matches `logs/remind.log:17-22` exactly:
   `REMIND 2026-02-12 Sprint planning` (should be 2026-12-02), `...04-12 Dentist`, `...09-12 Quarterly review`, then
   `ERROR dates: invalid date 2026-15-12 (month 15)`, `...24-12 (month 24)`, `...31-12 (month 31)`.
4. `lib/dates.sh` validator works correctly; it rightly rejects the bad dates. `--iso` path (`bin/remind.sh:9`) bypasses import.sh and worked fine before Dec 1 (`logs/remind.log:1-14`; the `2026-11-31` error on line 10 is a genuinely invalid input, expected behaviour).

## Hypotheses
Proven, not hypothetical. After the fix, expected output: 2026-12-02, 12-04, 12-09, 12-15, 12-24, 12-31, no errors. Verify with `sh bin/remind.sh imports/team-december.csv`.

## Open questions
- None blocking. `%02d` already handles missing leading zeros; awk's `%d` with "09" parses as 9 (decimal), fine.

## Where to look first
- `lib/import.sh:11` — the one-line fix (swap d[1]/d[2]).
- Do not change `lib/dates.sh` or `lib/schedule.sh`; they are shared with the working `--iso` path.

## Not examined
- No test suite exists in the repo. Didn't test the edge case where the CSV `text` contains commas (handled by `sub` on line 10; looks fine).
