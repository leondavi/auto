# Findings

**Summary:** Proven cause: `lib/import.sh` swaps day and month when turning DD/MM/YYYY into ISO. Days 1–12 become wrong dates (for example 2/12 → 2026-02-12), and days over 12 become invalid months that the validator rejects. The fix belongs in `lib/import.sh:11` only. `lib/dates.sh` and `lib/schedule.sh` work correctly, and the `--iso` path depends on them, so leave them alone.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` puts d[1] (the day) in the month slot and d[2] (the month) in the day slot.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` README.md:8-9 also says the export uses day/month/year.
3. `logs/remind.log:17`: `REMIND 2026-02-12 Sprint planning` comes from CSV line `2/12/2026,Sprint planning` and should be 2026-12-02. Lines 18-19 show the same problem.
4. `logs/remind.log:20`: `ERROR dates: invalid date 2026-15-12 (month 15)` comes from `15/12/2026`. Lines 21-22 show the same for the 24th and 31st.
5. `logs/remind.log:10`: `ERROR dates: invalid date 2026-11-31 (day 31)` is from the `--iso` path before the export was switched on. The date really is invalid, so the validator is right and this is not part of this bug.

## Fix
At `lib/import.sh:11`, swap the arguments to `d[3], d[2], d[1]`. Expected result for imports/team-december.csv: 2026-12-02, -04, -09, -15, -24 and -31, giving 6 reminders and 0 errors.
Check it with: `sh bin/remind.sh imports/team-december.csv`

## Hypotheses
None open. The log matches the swap exactly.

## Open questions
- `personal.txt` (the `--iso` input in the log) is not in the repo, so that path can't be re-run directly. It doesn't use import.sh, so the fix doesn't affect it.

## Where to look first
- `lib/import.sh`: the only place with the bug.

## Not examined
I didn't run the scripts. The code and log were enough to settle the cause.
