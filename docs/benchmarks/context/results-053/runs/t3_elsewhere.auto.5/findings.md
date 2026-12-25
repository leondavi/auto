# Findings

**Summary:** Cause found: `lib/import.sh` swaps day and month when it converts DD/MM/YYYY export dates to ISO. The fix belongs in `lib/import.sh:11` only. `dates.sh` and `schedule.sh` are correct and should be left alone.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` — d[1] is the day and d[2] the month (see the comment at `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`). So the output is YYYY-DD-MM.
2. `logs/remind.log:17` — `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning` — the CSV has `2/12/2026,Sprint planning` (`imports/team-december.csv:2`). This is the "doesn't look right" symptom: day 2 of December came out as 12 February.
3. `logs/remind.log:20` — `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)` — the same swap; days above 12 end up in the month field, so the date is rejected. The same happens on lines 21–22 for 24 and 31.
4. `logs/remind.log:10` — `ERROR dates: invalid date 2026-11-31 (day 31)` — this is from the `--iso personal.txt` path before the export was switched on. It is a correct rejection of a bad date in that input (personal.txt is not in the repo). It is unrelated; don't "fix" `valid_iso`.

## Hypotheses
- The fix is to change the line to `d[3], d[2], d[1]`. Test: `sh bin/remind.sh imports/team-december.csv` should print 2026-12-02, -04, -09, -15, -24 and -31, with no errors. I did not run it (investigation only), but tracing the code makes the result clear.

## Open questions
- None significant. `personal.txt` is not in the repo, so the `--iso` path can't be retested with real data, and it doesn't use import.sh anyway.

## Where to look first
- `lib/import.sh:11` (the one-line fix).

## Not examined
- README.md (not needed).
