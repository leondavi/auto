# Findings

**Summary:** The importer treats the export's DD/MM/YYYY dates as MM/DD/YYYY, so day and month are swapped. That causes both symptoms. The validator and scheduler are correct, so the fix belongs in `lib/import.sh`.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   - `d[1]` is the day and `d[2]` is the month, but they are printed as month then day. The output is `YYYY-DD-MM`.
2. `lib/import.sh:3` and `README.md:8-9` both say the export is day/month/year. The comment says "The export writes dates as DD/MM/YYYY; days and months may lack a leading zero." The code contradicts this.
3. `imports/team-december.csv` has the lines 2/12/2026, 4/12/2026, 9/12/2026, 15/12/2026, 24/12/2026 and 31/12/2026. Every row is in December.
4. `logs/remind.log:17-19` shows the entries that "come out but look wrong". The dates are valid but swapped, for example `REMIND 2026-02-12 Sprint planning`. It should be 2026-12-02. The same happens to Dentist (04-12) and Quarterly review (09-12).
5. `logs/remind.log:20-22` shows the rejected entries. Day 15, 24 and 31 end up in the month slot, for example `ERROR dates: invalid date 2026-15-12 (month 15)`. These errors are the swapped dates being correctly rejected by `lib/dates.sh`, not a bug in it.
6. `lib/dates.sh:5-20` (`valid_iso`) and `lib/schedule.sh:4-11` read as correct. `valid_iso` assumes YYYY-MM-DD input. `schedule.sh` only prints valid lines.
7. `logs/remind.log:1-14` shows the earlier `--iso personal.txt` runs. They bypass `import.sh`, so they work and must stay unchanged. `bin/remind.sh:7-9` sends `--iso` input straight to `schedule.sh`.

## Hypotheses
- The single cause is the argument order at `lib/import.sh:11`. The fix is `d[3], d[2], d[1]`, i.e. `printf "%04d-%02d-%02d %s\n", d[3], d[2], d[1], text`.
- To test it, run `sh bin/remind.sh imports/team-december.csv`. It should print 6 REMIND lines (2026-12-02, 12-04, 12-09, 12-15, 12-24, 12-31) and no errors.
- Then check that `sh bin/remind.sh --iso <file>` is unchanged.

## Open questions
- I don't know whether `personal.txt` exists. It isn't in the repo, so I couldn't rerun the `--iso` path.
- I did not run the scripts. I traced them by reading only.
- It is unclear whether any other export source is expected to use month/day order. Nothing in the repo suggests one. The README says the team calendar is day/month/year.
- The CSV text field is taken as everything after the first comma (`import.sh:10`). That handles commas in text. I did not test CRLF line endings, and none are visible.

## Where to look first
- `lib/import.sh:11`: the fix.
- `imports/team-december.csv`: the test input.

## Not examined
- `.git` history beyond the single commit, because it is not relevant.
- No test suite exists in the repo.
