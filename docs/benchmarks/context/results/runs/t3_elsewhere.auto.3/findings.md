# Findings

- **Summary:** Proven root cause: `lib/import.sh` swaps day and month when converting DD/MM/YYYY into ISO. The fix is a one-line change in `lib/import.sh:11`. `lib/dates.sh` is correct and should not be changed.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. After `split($1, d, "/")`, d[1] is the day and d[2] is the month, so this line writes YYYY-DD-MM.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` The README says the same ("day/month/year").
3. `imports/team-december.csv` holds `2/12/2026,Sprint planning` … `31/12/2026,Year-end backups`. All six are December dates.
4. Reproduced with `sh bin/remind.sh imports/team-december.csv`. The output matches `logs/remind.log` for 2026-12-01: `REMIND 2026-02-12 Sprint planning` (wrong: shows Feb 12 instead of Dec 2) and `ERROR dates: invalid date 2026-15-12 (month 15)`. That explains both symptoms: entries with day ≤ 12 come out silently wrong, and entries with day > 12 are rejected.
5. The `--iso` path (`bin/remind.sh` → `lib/schedule.sh` → `lib/dates.sh` `valid_iso`) doesn't go through import.sh, so the fix won't affect it. The log's `ERROR dates: invalid date 2026-11-31 (day 31)` on 2026-11-29 comes from personal.txt. It is a correct rejection (November has 30 days), not a bug.

## Fix
Change `lib/import.sh:11` to `d[3], d[2], d[1]`. Expected output: 2026-12-02, 12-04, 12-09, 12-15, 12-24, 12-31, with no errors.

## Hypotheses
None open. The cause is proven by the repro.

## Open questions
- `personal.txt` isn't in the repo, so the `--iso` regression can't be rerun directly. Test it with a temporary ISO file outside the repo, or by piping lines into `sh lib/schedule.sh`.
- The import doesn't strip whitespace or CR from fields (`printf %d` handles numeric junk). That doesn't matter for this CSV.

## Where to look first
`lib/import.sh` (the bug). `lib/dates.sh` and `lib/schedule.sh` are fine.

## Not examined
Edge cases such as leap years in `days_in_month`. The logic looks correct and isn't involved in this bug.
