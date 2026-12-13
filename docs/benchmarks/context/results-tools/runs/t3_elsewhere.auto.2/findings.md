# Findings

**Summary:** Cause found and reproduced. `lib/import.sh` swaps day and month when it converts the DD/MM/YYYY export to ISO. Days 13 and up come out as month > 12 and are rejected. Days 1–12 pass validation but carry the wrong date (for example 2/12 becomes 2026-02-12 instead of 2026-12-02). The fix is one line in `lib/import.sh`. The validator (`lib/dates.sh`) and `lib/schedule.sh` are correct and should stay as they are.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `d[1]` is the day and `d[2]` is the month, so this prints YYYY-DD-MM.
2. `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` README.md:8-9 says the same ("day/month/year"). So the intended order is clear.
3. `imports/team-december.csv:2` — `2/12/2026,Sprint planning`. Every row is a December date.
4. `logs/remind.log:17` — `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning` (wrong date: it should be 2026-12-02). Also `logs/remind.log:20` — `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)`.
5. Reproduced with `sh bin/remind.sh imports/team-december.csv`. The output matches the log exactly: 3 wrong REMIND lines and 3 month-15/24/31 errors.
6. `logs/remind.log:10` — `ERROR dates: invalid date 2026-11-31 (day 31)` comes from the `--iso` path. It is a correct rejection of bad personal input, not part of this bug.

## Fix (for the next agent)
Change `lib/import.sh:11` to `printf "%04d-%02d-%02d %s\n", d[3], d[2], d[1], text`.
Expected output: REMIND 2026-12-02, 12-04, 12-09, 12-15, 12-24, 12-31, with no errors.
- Leave `lib/dates.sh` alone. Loosening it would hide the bug and break the correct rejection of 2026-11-31.
- The `--iso` path (`bin/remind.sh:9`) never touches import.sh, so it is unaffected.

## Hypotheses
None open; the cause is proven by the reproduction.

## Open questions
- Text that contains commas is kept as-is (`sub(/^[^,]*,/...)`). Quoted CSV fields are not handled. This is not part of the report.

## Where to look first
- `lib/import.sh` — the only file that needs to change.

## Not examined
- No tests exist in the repo. I did not create one because I was not allowed to change files.
