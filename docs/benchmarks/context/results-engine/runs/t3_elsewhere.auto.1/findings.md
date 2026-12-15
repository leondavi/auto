# Findings

- **Summary:** Proven, and I reproduced it. `lib/import.sh` mixes up day and month when it turns DD/MM/YYYY into ISO. The fix is one line in `lib/import.sh:11`. `lib/dates.sh` and `lib/schedule.sh` work as they should, so leave them alone.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   After `split($1, d, "/")` on DD/MM/YYYY, d[1] is the day and d[2] is the month. The ISO output needs month then day, so the line should use `d[3], d[2], d[1]`.
   The header comment agrees: `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
2. Running `sh bin/remind.sh imports/team-december.csv` now gives the same output as the log:
   `REMIND 2026-02-12 Sprint planning`, `REMIND 2026-04-12 Dentist`, `REMIND 2026-09-12 Quarterly review`,
   then `ERROR dates: invalid date 2026-15-12 (month 15)`, plus the same error for 24 and 31.
   So days 1–12 come out with the wrong date (the "don't look right" part of the report), and days 13 and up are rejected.
3. `logs/remind.log:17-22` shows the same thing from the run on 2026-12-01.
4. `logs/remind.log:10` — `ERROR dates: invalid date 2026-11-31 (day 31)` is from the `--iso` path on 2026-11-29. That rejection is correct (Nov 31 doesn't exist) and is not part of this bug.
5. `lib/dates.sh:11` `  m=${m#0}; d=${d#0}` strips the leading zero so that "08"/"09" aren't read as octal. This is fine.

## Hypotheses
None open. Expected output after the fix: 2026-12-02, 2026-12-04, 2026-12-09, 2026-12-15, 2026-12-24 and 2026-12-31, with 0 errors.

## Open questions
- The `,` split in import.sh breaks entries whose text contains a comma or quotes. Line 10 keeps the rest of the line, so the text survives, but quoted CSV fields would keep their quotes. This doesn't affect the current data.

## Where to look first
- `lib/import.sh:11`: swap `d[1]` and `d[2]`.
- Check the result with `sh bin/remind.sh imports/team-december.csv`. The `--iso` path (`bin/remind.sh:9`) doesn't go through import.sh, so it isn't affected.

## Not examined
- `personal.txt` (the `--iso` input in the log) isn't in the repo, so I couldn't rerun that path. It doesn't touch the changed code.
