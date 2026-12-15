# Findings

**Summary:** The cause is proven. `lib/import.sh` swaps day and month when it turns DD/MM/YYYY into ISO. Every exported date comes out as YYYY-DD-MM. When the day is 13 or more, the validator rejects it. When the day is 12 or less, the date is accepted but lands in the wrong month. The fix is a one-line change in `lib/import.sh`. `lib/dates.sh` is correct and should not be changed.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. After `split($1, d, "/")` on DD/MM/YYYY, `d[1]` is the day and `d[2]` is the month, so this prints YYYY-DD-MM.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` The comment says what the format is, but the code doesn't follow it. README.md:8-9 also says "day/month/year".
3. I ran `sh bin/remind.sh imports/team-december.csv` and got output identical to logs/remind.log:17-20:
   - `REMIND 2026-02-12 Sprint planning`: should be 2026-12-02 (wrong, but accepted)
   - `REMIND 2026-04-12 Dentist`, `REMIND 2026-09-12 Quarterly review`: wrong in the same way
   - `ERROR dates: invalid date 2026-15-12 (month 15)`, and the same for 24 and 31: rejected
4. `lib/dates.sh:5-29` (valid_iso, days_in_month) is correct. Before Dec 1, the `--iso` runs in logs/remind.log:1-14 worked, and the error at line 10 (`invalid date 2026-11-31 (day 31)`) was a genuinely invalid date.
5. The `--iso` path (`bin/remind.sh:9`) skips import.sh entirely, so fixing import.sh can't affect it.

## Fix
At `lib/import.sh:11`, change the argument order to `d[3], d[2], d[1]`. Expected output after the fix: 2026-12-02, 12-04, 12-09, 12-15, 12-24 and 12-31, with no errors. `%02d` already pads days and months that lack a leading zero.

## Open questions
- None about the cause. The `--iso` input file (`personal.txt`) isn't in the repo, but that path is unaffected anyway.

## Where to look first
- `lib/import.sh:11`: the only line to change.

## Not examined
- I only read the first 20 lines of logs/remind.log. The rest look like repeats of later daily runs.
