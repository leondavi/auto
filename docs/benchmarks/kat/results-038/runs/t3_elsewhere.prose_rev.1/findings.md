# Findings

- **Summary:** `lib/import.sh` treats the export's DD/MM/YYYY dates as MM/DD/YYYY. It swaps day and month when it writes the ISO date. The bug reproduces, and the fix belongs in that one line.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   - `split($1, d, "/")` gives d[1]=day, d[2]=month, d[3]=year, because the export is day/month/year.
   - The comment at `lib/import.sh:3` says so: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   - `README.md:8-9` says the same: "writes dates the European way (day/month/year)".
   - The printf uses d[1] as the month and d[2] as the day.
2. Reproduced with `sh bin/remind.sh imports/team-december.csv`:
   - `REMIND 2026-02-12 Sprint planning` (should be 12-02)
   - `REMIND 2026-04-12 Dentist` (should be 12-04)
   - `REMIND 2026-09-12 Quarterly review` (should be 12-09)
   - `ERROR dates: invalid date 2026-15-12 (month 15)`
   - `ERROR dates: invalid date 2026-24-12 (month 24)`
   - `ERROR dates: invalid date 2026-31-12 (month 31)`
   - Days 2, 4 and 9 give valid but wrong dates, so they were silently misdated. These are the "don't look right" entries.
   - Days 15, 24 and 31 give a month above 12 and are rejected. These are the "invalid dates" in the log.
3. `logs/remind.log:20-22` shows the same errors:
   - `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)`
   - `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-24-12 (month 24)`
   - `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-31-12 (month 31)`
4. `lib/dates.sh` and `lib/schedule.sh` behave correctly.
   - `valid_iso` correctly rejects month 15, 24 and 31.
   - `schedule.sh` just passes through whatever `import.sh` produces.
5. `bin/remind.sh:9` is the `--iso` path. It bypasses `import.sh` and feeds our own YYYY-MM-DD lines straight to `schedule.sh`. Changing `import.sh` does not affect it.
6. `logs/remind.log:10` has an older error: `2026-11-29T07:00:01Z ERROR dates: invalid date 2026-11-31 (day 31)`.
   - 31 November is not a real date.
   - That is probably genuine bad input, unrelated to this bug, and should stay rejected.
   - I did not read the rest of the log.

## Hypotheses
- Proven by the reproduction: swap `d[1]` and `d[2]` in the printf at `lib/import.sh:11`, so it reads `d[3], d[2], d[1]`.
- To test after the fix:
  - `sh bin/remind.sh imports/team-december.csv` should give 6 REMIND lines (2, 4, 9, 15, 24 and 31 December) and no errors.
  - `sh bin/remind.sh --iso <file>` should be unchanged.

## Open questions
- Do other exports, such as older US-format ones in `imports/`, depend on the current MM/DD order?
  - Only `team-december.csv` exists in `imports/`.
  - The README says the team calendar is always day/month, so the current order looks wrong for all exports.
  - The old log entries may show whether earlier exports used a different order.
- `repro.sh` is not in the repo, so there is no existing test. The next agent may want to run the commands above to verify.

## Where to look first
- `lib/import.sh:11`, the one-line fix.
- `logs/remind.log`, to check that earlier runs' behaviour is not affected.

## Not examined
- The full `logs/remind.log`: only the "invalid" lines were searched.
- Git history: there is a single commit.
- Edge cases in `import.sh`, such as CSV text with quoted commas or Windows line endings. They are unrelated to the reported symptom.
