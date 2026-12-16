# Findings

**Summary:** Root cause proven. `lib/import.sh` swaps day and month when it converts DD/MM/YYYY to ISO. The validator (`lib/dates.sh`) is correct and should not be changed. The fix is to swap two array indices in `lib/import.sh:11`.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   After `split($1, d, "/")` on a DD/MM/YYYY date, d[1] is the day and d[2] is the month. This line writes them as YYYY-DD-MM. It should be `d[3], d[2], d[1]`.
2. `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` The README (lines 8-9) says the same thing, so the intended input format is clear.
3. I reproduced the bug with `sh bin/remind.sh imports/team-december.csv`. The output matches `logs/remind.log:17-22` exactly:
   - Days 1-12 come out with day and month swapped, which explains the "don't look right" entries: `REMIND 2026-02-12 Sprint planning`, which should be 2026-12-02.
   - Days above 12 are rejected: `ERROR dates: invalid date 2026-15-12 (month 15)`, and the same for 24 and 31.
4. `logs/remind.log:10` — `ERROR dates: invalid date 2026-11-31 (day 31)`. This comes from the `--iso personal.txt` run on 2026-11-29. That input really is invalid (November has 30 days), so the error is correct and unrelated to this bug. Do not "fix" it.
5. The `--iso` path (`bin/remind.sh:9`) skips import.sh entirely. A change to import.sh therefore cannot affect it.

## Hypotheses
None open. The cause is proven by the reproduction above.

## Open questions
- The awk script splits on `,` and handles `text` with `sub` (`lib/import.sh:10`), so commas inside the text survive. Quoted CSV fields are not handled, but they don't appear in the current data.
- The CSV might have CRLF line endings. Not checked (no `od` was run). The output looked clean.

## Where to look first
- `lib/import.sh:11`: the one-line fix. After it, `sh bin/remind.sh imports/team-december.csv` should print 6 reminders for 2026-12-02, 12-04, 12-09, 12-15, 12-24 and 12-31, with no errors.

## Not examined
- `personal.txt` is not in the repository, so the `--iso` path could not be re-run against real data.
