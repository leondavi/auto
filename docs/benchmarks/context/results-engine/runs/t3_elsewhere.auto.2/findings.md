# Findings

**Summary:** Proven. `lib/import.sh` swaps day and month when it converts DD/MM/YYYY export dates to ISO. Days 13 and up turn into invalid months and get rejected. Days 1–12 turn into wrong dates (Dec 2 becomes Feb 12). The fix belongs in `lib/import.sh:11` only. The validator and the `--iso` path work correctly.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` — after `split($1, d, "/")` on DD/MM/YYYY, d[1]=day and d[2]=month. So this prints YYYY-DD-MM.
2. The comment in the same file at `lib/import.sh:3` states the format: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` The README agrees ("day/month/year").
3. `imports/team-december.csv:2` — `2/12/2026,Sprint planning` (all rows are December 2026).
4. `logs/remind.log:17` — `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning` (wrong date: should be 2026-12-02)
5. `logs/remind.log:20` — `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)` (same for 24 and 31, lines 21–22)
6. I ran `sh bin/remind.sh imports/team-december.csv` and got the same output as the log: 3 wrong dates and 3 errors.
7. `lib/dates.sh` (valid_iso) behaves correctly. It rejected these dates rightly, and it rightly rejected `2026-11-31` from the `--iso` path at `logs/remind.log:10`. Don't change it.

## Fix
At `lib/import.sh:11`, change `d[1], d[2]` to `d[2], d[1]`. Expected output after the fix: REMIND 2026-12-02, 12-04, 12-09, 12-15, 12-24, 12-31, with no errors. The `--iso` path (`bin/remind.sh:9`) doesn't go through import.sh, so it is unaffected.

## Hypotheses
None open. The cause is confirmed by reproducing it.

## Open questions
- I don't know whether the 2026-12-01 run sent any wrong Feb/Apr/Sep reminders downstream, and the repo doesn't show it.
- Exports may contain quoted fields or commas in the text. Text after the first comma is kept, which is fine. Quotes are not handled, but they aren't present in the data.

## Where to look first
- `lib/import.sh` — the only thing that needs to change.
- `bin/remind.sh` — use it to check: `sh bin/remind.sh imports/team-december.csv`.

## Not examined
- The `--iso` path wasn't re-run, because no `personal.txt` exists in the repo. It doesn't call import.sh anyway.
- I didn't check the CSV for CRLF line endings. The output showed no stray characters.
