# Findings

**Summary:** I found the cause and reproduced it. `lib/import.sh` turns the export's DD/MM/YYYY dates into YYYY-DD-MM because it puts the day where the month should go. Days ≤12 come out as wrong dates (for example 2026-02-12 instead of 2026-12-02). Days >12 are rejected as month 15/24/31. The fix belongs in `lib/import.sh:11` only. The validator (`lib/dates.sh`) is correct and should not change.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` — after `split($1, d, "/")` on `DD/MM/YYYY`, d[1] is the day and d[2] is the month. The output order is year, day, month. It should be `d[3], d[2], d[1]`.
2. `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` This confirms the intended format. `%02d` already handles the missing zero padding.
3. `imports/team-december.csv:2` — `2/12/2026,Sprint planning`. All rows are December 2026 in D/MM/YYYY form.
4. `logs/remind.log:17` — `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning`. This is the "don't look right" symptom.
5. `logs/remind.log:20` — `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)`. This is the "rejected" symptom. Lines 21–22 show the same for 24/12 and 31/12.
6. Running `sh bin/remind.sh imports/team-december.csv` now gives exactly the output in log lines 17–22.
7. `logs/remind.log:10` — `ERROR dates: invalid date 2026-11-31 (day 31)` comes from the `--iso personal.txt` path before the export was switched on. The validator is right to reject it (November has 30 days). It is not part of this bug and should be left alone.
8. `bin/remind.sh:9` (`--iso` path) skips import.sh, so changing import.sh cannot affect the personal reminders that already work.

## Hypotheses
- Proven: swapping d[1] and d[2] at import.sh:11 fixes it. Expected output after the fix: REMIND lines for 2026-12-02, -04, -09, -15, -24, -31, and no errors. Test with `sh bin/remind.sh imports/team-december.csv`.

## Open questions
- `personal.txt` is not in the repo, so I could not re-run the `--iso` path. It doesn't use import.sh, so the risk is low.

## Where to look first
- `lib/import.sh:11`: the one-line fix.

## Not examined
- `README.md`: I didn't read it. It is 11 lines and probably just usage notes.
