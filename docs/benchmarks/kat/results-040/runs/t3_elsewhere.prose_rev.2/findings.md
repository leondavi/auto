# Findings

**Summary:** The calendar importer swaps day and month. The export is DD/MM/YYYY, but `lib/import.sh` formats it as if it were MM/DD/YYYY. Days 13 and above then become "months" and fail validation. Days 12 and below become wrong but valid dates. The fix belongs in `lib/import.sh`. I changed no repo files. I did not re-run the pipeline; this comes from reading the code and the log.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   - `split($1, d, "/")` on `2/12/2026` gives d[1]=2 (day), d[2]=12 (month), d[3]=2026.
   - The printf puts d[1] in the month slot and d[2] in the day slot, so the output is `2026-02-12`.
2. `lib/import.sh:3`: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   - This confirms the input order. The code contradicts its own comment.
3. `README.md:8`: `Calendar exports come from the team calendar, which writes dates the European` (continues on the next line: `way (day/month/year).`)
   - This is a second confirmation of DD/MM/YYYY.
4. `logs/remind.log:17`: `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning`
   - Input was `2/12/2026`, which is 2 December. The output is 12 February, so the date is wrong but valid.
   - Lines 18 and 19 show the same problem: Dentist comes out as `2026-04-12` and Quarterly review as `2026-09-12`.
5. `logs/remind.log:20`: `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)`
   - Lines 21 and 22 are the same for `24/12` and `31/12`.
   - These are the "invalid dates" in the report. Entries 15, 24 and 31 December are dropped.
6. `imports/team-december.csv:2-7` holds 6 entries.
   - All are in December 2026, with no leading zeros: `2/12/2026`, `4/12/2026`, `9/12/2026`, `15/12/2026`, `24/12/2026`, `31/12/2026`.
   - Three come out wrong and three are rejected, so none are correct. Today is 2026-12-17.
7. `lib/schedule.sh:8` calls `valid_iso`, and `lib/dates.sh:12-18` does the validation. Both behave correctly.
   - Evidence: the November `--iso` runs in the log have 0 errors, and `2026-11-31` is correctly rejected at `logs/remind.log:10`.
8. `bin/remind.sh:7-9`: the `--iso` path skips `import.sh` entirely. It is unaffected and must stay as it is.

## Hypotheses
- Proven by reading: swapping to `d[2], d[1]` in `lib/import.sh:11` should give `2026-12-02` and so on.
- To test: run `sh bin/remind.sh imports/team-december.csv`.
  - Expected after the fix: 6 REMIND lines for 2026-12-02, 04, 09, 15, 24 and 31, and no errors.
  - Also run `sh bin/remind.sh --iso <file>` on a sample to confirm nothing changed.

## Open questions
- Whether other exports use MM/DD. Only one file exists, and the README says all team exports are day/month/year.
- Whether the log should be corrected or backfilled. It looks like a record of past runs, so probably not.
- Whether `schedule.sh` should skip past dates. Nothing suggests it should.

## Where to look first
- `lib/import.sh:11`: the one-line cause (argument order in `printf`).

## Not examined
- I did not execute any script, so the pipeline output is inferred from the code and the log.
- I did not check the git history.
- I did not look at how the log is produced. No wrapper or cron script is in the repo.
