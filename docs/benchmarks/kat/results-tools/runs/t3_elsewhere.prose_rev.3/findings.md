# Findings

**Summary:** The cause is in `lib/import.sh`. It treats the export's DD/MM/YYYY dates as MM/DD/YYYY, so day and month are swapped. Days of 13 or more then become invalid months, and the valid-looking entries come out with the wrong date. `lib/dates.sh` and `lib/schedule.sh` behave correctly. I did not run anything; this comes from reading the code and the log.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   The output is year, d[1], d[2]. For a DD/MM/YYYY input, d[1] is the day and d[2] is the month. So the day lands in the month slot and the month in the day slot.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   `README.md:8` says the same: "Calendar exports come from the team calendar, which writes dates the European way (day/month/year)." So the intended order is documented. The code contradicts it.
3. `imports/team-december.csv:2-7`: the dates are `2/12/2026`, `4/12/2026`, `9/12/2026`, `15/12/2026`, `24/12/2026`, `31/12/2026`.
   The second field is always 12, so these are all December dates in D/M/YYYY order.
4. `logs/remind.log:17-22` match the swap exactly:
   - `REMIND 2026-02-12 Sprint planning` (should be 2026-12-02)
   - `REMIND 2026-04-12 Dentist` (should be 2026-12-04)
   - `REMIND 2026-09-12 Quarterly review` (should be 2026-12-09)
   - `ERROR dates: invalid date 2026-15-12 (month 15)`
   - `ERROR dates: invalid date 2026-24-12 (month 24)`
   - `ERROR dates: invalid date 2026-31-12 (month 31)`
   The "ones that do come out don't look right" are the three wrongly dated entries, which are silently wrong. The errors are the three entries with a day of 13 or more.
5. `lib/schedule.sh:8` calls `valid_iso "$date"`, and `lib/dates.sh:5-20` validates correctly. The ERROR lines are the validator doing its job on bad input from the importer. The `--iso` path (`bin/remind.sh:9`) skips the importer, and the November log lines show it working. The validator should not be changed.
6. `lib/import.sh:7-8` rejects lines that don't split into three parts on `/`. `lib/import.sh:9-10` keeps the text after the first comma, so text containing commas is preserved. Neither needs changing.

## Hypotheses
- The fix is to change the `printf` argument order on `lib/import.sh:11` to `d[3], d[2], d[1]` (year, month, day). The `%04d/%02d` formats already handle the missing leading zeros.
- To test, run `sh bin/remind.sh imports/team-december.csv`. The expected output is six REMIND lines dated 2026-12-02, 12-04, 12-09, 12-15, 12-24 and 12-31, with no errors.
- Regression check: `sh bin/remind.sh --iso <file>` should be unchanged.

## Open questions
- Whether any other export feeds this importer in US order (MM/DD). Only one CSV exists and the README says all exports are European, so I assume not.
- Whether the earlier wrong 2026-12-01 output has been acted on or needs a re-run. Nothing in the repo says.

## Where to look first
- `lib/import.sh:11`: the one-line cause.
- `imports/team-december.csv`: use it as the test input.

## Not examined
- Git history: there is only one commit.
- CRLF line endings or quoted CSV fields: the sample data has neither.
- The `.git` internals and the sample hooks: irrelevant.
