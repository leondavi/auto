# Findings

**Summary:** The cause is in `lib/import.sh`. It reads the export's DD/MM/YYYY dates as MM/DD/YYYY, so day and month are swapped. The fix belongs there. `lib/dates.sh` and `lib/schedule.sh` are correct. I did not run anything; this comes from reading the code and the log.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   - `d[1]` is the first field of the export date, which is the day. It is printed in the month slot.
   - `d[2]` is the second field, which is the month. It is printed in the day slot.
   - The correct order is `d[3], d[2], d[1]`.
2. `lib/import.sh:3` states the format: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` The README (`README.md:8`) agrees: "writes dates the European way (day/month/year)". The code contradicts both.
3. `logs/remind.log:17-22` shows the effect on `imports/team-december.csv`.
   - Entries with a day of 12 or less come out swapped but still valid. These are the ones that "don't look right":
     - `REMIND 2026-02-12 Sprint planning`, from 2/12/2026 (should be 2026-12-02)
     - `REMIND 2026-04-12 Dentist`, from 4/12/2026 (should be 2026-12-04)
     - `REMIND 2026-09-12 Quarterly review`, from 9/12/2026 (should be 2026-12-09)
   - Entries with a day above 12 become an invalid month and are rejected:
     - `ERROR dates: invalid date 2026-15-12 (month 15)`
     - `ERROR dates: invalid date 2026-24-12 (month 24)`
     - `ERROR dates: invalid date 2026-31-12 (month 31)`
4. `lib/dates.sh:5-20` (`valid_iso`) is correct. It rejected exactly the malformed dates. Earlier errors, such as `2026-11-31` in the log at line 10, were genuinely invalid dates in `personal.txt`. They are unrelated.
5. `bin/remind.sh:9` is the `--iso` path. It does not use `import.sh`, so it is unaffected by the bug. Only the CSV path at `bin/remind.sh:11` goes through the import.
   - Before 2026-12-01 only `--iso personal.txt` was run, which is why nothing broke earlier.
6. `lib/schedule.sh` only validates and prints. It has no date-order logic.

## Hypotheses
The fix is to swap the arguments at `lib/import.sh:11` to `d[3], d[2], d[1]`. This is nearly certain.
- To test, run `sh bin/remind.sh imports/team-december.csv`. The expected output is 2026-12-02, 12-04, 12-09, 12-15, 12-24 and 12-31, with no errors.
- Also run `sh bin/remind.sh --iso <file>` as a regression check.

## Open questions
- Is any other CSV in use with US-style MM/DD dates? Only `imports/team-december.csv` exists. The README says the exports are European, so I assume not.
- Should the README or the comments change? They are already correct.

## Where to look first
- `lib/import.sh:11`, the one-line fix.
- `imports/team-december.csv`, as test input.

## Not examined
- Git history. The repo has a single commit.
- `personal.txt`, which is not in the repo.
- Edge cases in `import.sh`, such as CRLF line endings or quoted commas in the text. `awk -F','` plus the `sub` handles commas in the text. These are outside the reported problem.
