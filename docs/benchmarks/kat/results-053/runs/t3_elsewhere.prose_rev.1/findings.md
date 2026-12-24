# Findings

- **Summary:** The cause is in the importer, not the validator. `lib/import.sh` treats the DD/MM/YYYY export as MM/DD/YYYY, so day and month are swapped. I reproduced it and changed no repo files.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   - The export is day/month/year, so `d[1]` is the day and `d[2]` is the month. The line prints them as month then day.
   - The header comment at `lib/import.sh:3` says the same: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
2. `imports/team-december.csv:2-7` has rows such as `2/12/2026,Sprint planning` and `15/12/2026,Office party`.
   - `2/12/2026` becomes `2026-02-12`, which is valid but wrong (it should be 2026-12-02). This explains why the reminders that come out "don't look right".
   - `15/12`, `24/12` and `31/12` become `2026-15-12`, `2026-24-12` and `2026-31-12`. The validator rejects them as month 15, 24 and 31.
3. Running `sh bin/remind.sh imports/team-december.csv` reproduces `logs/remind.log:17-22`:
   - It prints `REMIND 2026-02-12 Sprint planning`, `REMIND 2026-04-12 Dentist` and `REMIND 2026-09-12 Quarterly review`.
   - It reports errors for 2026-15-12, 2026-24-12 and 2026-31-12.
4. `lib/dates.sh:5-20` (`valid_iso`) and `lib/schedule.sh:8` (`if valid_iso "$date"; then`) behave correctly.
   - The log line `logs/remind.log:10` (`ERROR dates: invalid date 2026-11-31 (day 31)`) is a legitimate rejection of a bad November date from `--iso personal.txt`. It is not related to this bug.
5. The `--iso` path (`bin/remind.sh:7-9`) bypasses `import.sh`. It worked before 2026-12-01 (`logs/remind.log:1-14`) and must stay unchanged.
6. `README.md:8-10` documents that the export is day/month/year and that `import.sh` converts it.

## Hypotheses
The fix is to swap the arguments on `lib/import.sh:11` to `d[3], d[2], d[1]`. To test it, run `sh bin/remind.sh imports/team-december.csv`. The expected output is six REMIND lines: 2026-12-02, 2026-12-04, 2026-12-09, 2026-12-15, 2026-12-24 and 2026-12-31, with no errors. Then run `sh bin/remind.sh --iso <file>` to confirm that path is unchanged.

## Open questions
- Does a test file or a `repro.sh` exist? None is in the repo.
- Could other exports use MM/DD? The README says the team calendar is always day/month, so I assume not.
- `personal.txt` is not in the repo, so I could not run the `--iso` path against real data.

## Where to look first
- `lib/import.sh:11`: the one-line fix.
- `lib/dates.sh` and `lib/schedule.sh`: leave them alone. The validator rejecting 2026-15-12 and 2026-11-31 is correct.

## Not examined
- `.git` history: there is a single commit, so it holds nothing useful.
- `logs/` entries before 12-01: I only checked that they use the `--iso` path.
