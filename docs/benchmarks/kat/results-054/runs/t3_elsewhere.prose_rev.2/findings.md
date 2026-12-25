# Findings

- **Summary:** `lib/import.sh` treats the team export's DD/MM/YYYY dates as MM/DD/YYYY, so day and month are swapped. That causes both symptoms. The fix belongs in `lib/import.sh`, line 11. I didn't run anything; this comes from reading the code and the log.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   - `d[1]` is the first field, which is the day in the export. It is written to the month slot, and `d[2]` (the month) is written to the day slot.
   - Header comment `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` So the code contradicts its own comment.
   - README.md:8-9 agrees the export is day/month/year: `Calendar exports come from the team calendar, which writes dates the European`.
2. `logs/remind.log:17-19` are the "don't look right" entries. Their dates are swapped but still valid:
   - `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning`. The CSV has `2/12/2026`, which should be 2026-12-02.
   - `REMIND 2026-04-12 Dentist` (should be 2026-12-04) and `REMIND 2026-09-12 Quarterly review` (should be 2026-12-09).
3. `logs/remind.log:20-22` are the rejected dates. A day above 12 lands in the month slot:
   - `ERROR dates: invalid date 2026-15-12 (month 15)`
   - `ERROR dates: invalid date 2026-24-12 (month 24)`
   - `ERROR dates: invalid date 2026-31-12 (month 31)`
   - `imports/team-december.csv:5-7` are the source rows: `15/12/2026,Office party`, `24/12/2026,Send gifts`, `31/12/2026,Year-end backups`.
4. The validator and scheduler look correct, and the `--iso` path doesn't use the importer:
   - `lib/dates.sh:5-20` (`valid_iso`) rejects only a bad month or day. Its `${m#0}` and `${d#0}` handling is fine for `08` and `09`.
   - `lib/schedule.sh:8` is `if valid_iso "$date"; then`.
   - `bin/remind.sh:9` is `cat "$@" | sh "$here/lib/schedule.sh"`.
   - The November log (`logs/remind.log:1-14`) uses `--iso personal.txt`. It worked, apart from a legitimately invalid `2026-11-31` on 11-29, which is correct rejection.
   - Don't change `dates.sh` or `schedule.sh`.
5. `lib/import.sh:11` uses `%02d` and `%04d` on awk fields, so the missing leading zeros in the CSV (`2/12/2026`) are already handled.

## Hypotheses
- Proven by reading, not by running: swapping `d[1]` and `d[2]` on line 11 gives `printf "%04d-%02d-%02d %s\n", d[3], d[2], d[1], text`.
- To test: run `sh bin/remind.sh imports/team-december.csv`. Expect six `REMIND 2026-12-DD` lines with days 02, 04, 09, 15, 24 and 31, in that order, and no errors.
- Also run `sh lib/import.sh imports/team-december.csv` on its own to see the ISO lines.
- Run `sh bin/remind.sh --iso <file>` with a valid and an invalid date to confirm the ISO path is unchanged.

## Open questions
- Is any other export, such as other `imports/*.csv` files, in US format? Only `imports/team-december.csv` exists, and the README says exports are day/month.
- The `--iso` path isn't affected, but its input file `personal.txt` isn't in the repo, so I couldn't test it.
- The log doesn't show where stderr goes. Not relevant to the fix.

## Where to look first
- `lib/import.sh:11` is the one-line fix.
- `imports/team-december.csv` is the test input.
- `logs/remind.log:15-23` is the evidence of the failing run.

## Not examined
- `.git` history. There is a single commit, `b68c36b`.
- Any `repro.sh`. None exists in the repo.
- Edge cases such as year-less dates or CRLF line endings in the CSV. The sample has neither.
