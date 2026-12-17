# Findings: December calendar reminders

## Summary

The calendar export importer swaps the day and month when it builds ISO dates. `lib/import.sh` reads `D/M/YYYY` (as the export and README describe) but prints `YYYY-DD-MM`. Dates whose day is 12 or less come out wrong but look valid (e.g. 2/12/2026 becomes 2026-02-12). Dates whose day is 13 or more produce an invalid month and are rejected. The fix belongs in `lib/import.sh`, in the `printf` on line 11. `lib/dates.sh` and `lib/schedule.sh` are behaving correctly.

## Observations

1. **The swapped printf is the cause.** `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `d[1]` is the day and `d[2]` is the month (the input is D/M/YYYY, per the comment on `lib/import.sh:3` and `README.md:8-9`). The output should be year, month, day, i.e. `d[3], d[2], d[1]`. The format is currently putting day into the month slot and month into the day slot.

2. **The log confirms the swap.** `logs/remind.log:17-19` (run on 2026-12-01 against the export):
   - `REMIND 2026-02-12 Sprint planning`. The CSV row is `2/12/2026,Sprint planning` (`imports/team-december.csv:2`), which should be 2026-12-02.
   - `REMIND 2026-04-12 Dentist`. CSV row `4/12/2026` (`imports/team-december.csv:3`), should be 2026-12-04.
   - `REMIND 2026-09-12 Quarterly review`. CSV row `9/12/2026` (`imports/team-december.csv:4`), should be 2026-12-09.
   These three come out as wrong-but-valid dates (they are in the past relative to today, 2026-12-17). They are the "don't look right" cases.

3. **The rejections are the same bug.** `logs/remind.log:20-22`:
   - `ERROR dates: invalid date 2026-15-12 (month 15)`. CSV row `15/12/2026,Office party` (`imports/team-december.csv:5`).
   - `ERROR dates: invalid date 2026-24-12 (month 24)`. CSV row `24/12/2026,Send gifts` (`imports/team-december.csv:6`).
   - `ERROR dates: invalid date 2026-31-12 (month 31)`. CSV row `31/12/2026,Year-end backups` (`imports/team-december.csv:7`).
   These are valid December dates that the swap turns into invalid months. The "3 reminders, 3 errors" summary on `logs/remind.log:23` matches: 3 wrong-valid + 3 rejected = 6 CSV rows.

4. **The validator is fine.** `lib/dates.sh:12-18` correctly rejects month 15/24/31 and checks day against `days_in_month`. It receives `2026-15-12` and rejects it as designed. Do not change it to "fix" this.

5. **The `--iso` path is unaffected.** `bin/remind.sh:7-9` sends `--iso` input straight to `lib/schedule.sh`, skipping `import.sh`. The earlier `personal.txt` runs (`logs/remind.log:1-14`) are on that path and are not part of this bug. The `2026-11-31` error at `logs/remind.log:10` is a genuinely invalid entry in `personal.txt`, not an importer problem, and should stay rejected.

6. **Dispatch.** `bin/remind.sh:11` sends non-`--iso` arguments through `lib/import.sh` and then `lib/schedule.sh`. That is the path the team export takes.

## Hypotheses

- **H1 (main, strong):** Swapping `d[1]` and `d[2]` in `lib/import.sh:11` explains every symptom: the three valid-looking wrong dates and the three invalid-month rejections. Test: after changing the order to `d[3], d[2], d[1]`, run `sh bin/remind.sh imports/team-december.csv`. Expect `REMIND 2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`, with 0 errors. Also run the `--iso` path on `personal.txt` and confirm the output is unchanged apart from the still-expected `2026-11-31` rejection.

- **H2 (secondary, to check):** Zero-padding. The `%02d` format pads single-digit day/month values, so `2/12/2026` is handled. Padding does not cause the reported issues, but the fix should be tested with a single-digit day and month (e.g. `5/3/2026` should become `2026-03-05`).

## Open questions

- Whether the export ever writes ISO or US-style dates. The comment at `lib/import.sh:3` and `README.md:8-9` say D/M/Y only. No sample of the real export beyond `imports/team-december.csv` was checked. If the real export is US-style for some rows, the fix would need to change.
- Whether `logs/remind.log` entries for earlier calendar exports exist. The only export run in the log is the 2026-12-01 one.
- Whether downstream consumers already stored the wrong dates from the 2026-12-01 run. This is outside the repo and not visible here.

## Where to look first

1. `lib/import.sh:11`. The `printf` argument order. This is the fix location.
2. `lib/import.sh:3` and `README.md:8-9`. The documented date format (D/M/Y), which the fix must match.
3. `logs/remind.log:15-23`. The 2026-12-01 export run and its output.
4. `imports/team-december.csv`. Input rows to use as test cases.

## Not examined

- `.git` history. I did not run `git log` or `git blame` to see when line 11 changed or whether an earlier version was correct. This could show whether the swap is a recent regression.
- Any tests. No test directory was found in the Glob output, so none were examined.
- `lib/schedule.sh` beyond its read-through. It only reads `YYYY-MM-DD text` lines and calls `valid_iso`; it has no date logic of its own.
- Whether `repro.sh` or any `sh bin/*` helper exists beyond `bin/remind.sh`. The Glob listed only `bin/remind.sh`.
- I did not run the script. Shell command execution was not used in this investigation, so H1 is supported by reading the code and matching the log, not by a live reproduction.
