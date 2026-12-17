# Findings

- **Summary:** The cause is in `lib/import.sh`. It treats the export's DD/MM/YYYY dates as MM/DD/YYYY, so day and month are swapped. Dates with day > 12 are rejected as invalid, and dates with day <= 12 come out as the wrong date. The validator and scheduler are correct.

## Observations

1. `lib/import.sh:11`:
   `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `d[1]` is the day and `d[2]` is the month, because the export is day/month/year. The output therefore has the month in the day slot and the day in the month slot.
   - The header comment at `lib/import.sh:3` says: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   - README line 8 says the same: `Calendar exports come from the team calendar, which writes dates the European`.

2. I ran `sh bin/remind.sh imports/team-december.csv`. The output matches `logs/remind.log:17-22`:
   ```
   REMIND 2026-02-12 Sprint planning   (input 2/12/2026, should be 2026-12-02)
   REMIND 2026-04-12 Dentist           (should be 2026-12-04)
   REMIND 2026-09-12 Quarterly review  (should be 2026-12-09)
   ERROR dates: invalid date 2026-15-12 (month 15)
   ERROR dates: invalid date 2026-24-12 (month 24)
   ERROR dates: invalid date 2026-31-12 (month 31)
   ```
   - The three "valid" lines are wrong dates, not correct ones. That is the "don't look right" part of the report.
   - `imports/team-december.csv` has 6 data rows, for example `2/12/2026,Sprint planning` and `31/12/2026,Year-end backups`.

3. `lib/dates.sh` (`valid_iso`, `days_in_month`) is correct for ISO input.
   - It rejects month 15, 24 and 31 properly.
   - Its error text at `lib/dates.sh:13` (`invalid date $1 (month $m)`) is a symptom, not a cause.
   - `lib/schedule.sh` only calls `valid_iso` and prints.

4. `logs/remind.log:10` shows a legitimate rejection from before the export was enabled:
   `2026-11-29T07:00:01Z ERROR dates: invalid date 2026-11-31 (day 31)`
   - November has 30 days, so this rejection is correct.
   - It comes from `--iso personal.txt`, which does not go through `import.sh`.
   - Leave it alone.

5. The `--iso` path in `bin/remind.sh:9` (`cat "$@" | sh "$here/lib/schedule.sh"`) bypasses `import.sh`. Existing ISO users are unaffected, so the fix belongs only in `import.sh`.

## Hypotheses

- Proven by reproduction: swapping the argument order to `d[3], d[2], d[1]` on `lib/import.sh:11` should give 2026-12-02, 2026-12-04, 2026-12-09, 2026-12-15, 2026-12-24 and 2026-12-31. Test it by running `sh bin/remind.sh imports/team-december.csv`, which should then give 6 REMIND lines and 0 errors.
- I did not apply the fix, as instructed.

## Open questions

- Is `import.sh` used with any export that is actually MM/DD? The README and the comment both say all exports are DD/MM, so I assume not.
- `personal.txt` is not in the repo, so I could not run the `--iso` flow. That flow is unchanged by the fix.
- Nothing in the repo shows how the 2026-12-01 log lines were produced beyond `logs/remind.log`.

## Where to look first

- `lib/import.sh:11`: the swapped fields, and the only change needed.
- `imports/team-december.csv`: use it for the regression check.

## Not examined

- Edge cases in `import.sh`: quoted CSV fields, CRLF line endings, and commas in the text. The `text` handling at lines 9-10 looks fine for commas.
- `dates.sh` with `08` and `09` inputs. `${m#0}` strips the zero, so these are fine, but I did not run them.
- The git history, which has only one commit.
