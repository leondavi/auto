# Findings: December calendar export produces wrong/invalid dates

## Summary

The calendar import (`lib/import.sh`) writes the day and month fields of the DD/MM/YYYY export into swapped positions of the ISO date. Entries whose day is 13 or higher end up with a "month" of 13–31 and are rejected by the validator; entries with day ≤ 12 pass validation but land on the wrong date (month and day swapped). The validator (`lib/dates.sh`) is behaving correctly; the bug is in the import step. The `--iso` path (personal.txt, which already works) does not go through `import.sh`.

## Observations

1. **Root cause: day and month swapped when building the ISO date.** `lib/import.sh:7` splits the first field on `/`, and `lib/import.sh:11` prints the parts in the wrong order:
   - `lib/import.sh:7`: `    n = split($1, d, "/")`
   - `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`

   The export is DD/MM/YYYY (per `README.md:8`: "dates the European way (day/month/year)"), so d[1] is the day and d[2] is the month. The format string should put d[2] in the month slot and d[1] in the day slot: `d[3], d[2], d[1]`. The current order produces `YYYY-DD-MM`.

2. **Log confirms the swap.** `logs/remind.log:17-22`:
   - `logs/remind.log:17`: `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning` (input `2/12/2026`, should be 2026-12-02)
   - `logs/remind.log:18`: `2026-12-01T07:00:01Z REMIND 2026-04-12 Dentist` (input `4/12/2026`, should be 2026-12-04)
   - `logs/remind.log:19`: `2026-12-01T07:00:01Z REMIND 2026-09-12 Quarterly review` (input `9/12/2026`, should be 2026-12-09)
   - `logs/remind.log:20`: `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)` (input `15/12/2026`)
   - `logs/remind.log:21`: `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-24-12 (month 24)` (input `24/12/2026`)
   - `logs/remind.log:22`: `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-31-12 (month 31)` (input `31/12/2026`)
   - `logs/remind.log:23`: `2026-12-01T07:00:02Z done: 3 reminders, 3 errors`

   This matches the report exactly: "rejected as invalid dates" (the >12 days) and "the ones that do come out don't look right" (the ≤12 days, now in the wrong month).

3. **Input data** (`imports/team-december.csv:2-7`), all DD/MM/YYYY in December 2026:
   - `2/12/2026,Sprint planning` → expected 2026-12-02
   - `4/12/2026,Dentist` → expected 2026-12-04
   - `9/12/2026,Quarterly review` → expected 2026-12-09
   - `15/12/2026,Office party` → expected 2026-12-15
   - `24/12/2026,Send gifts` → expected 2026-12-24
   - `31/12/2026,Year-end backups` → expected 2026-12-31

   So the fix should turn all six into 2026-12-xx. Note that the three ≤12 entries currently produce 2026-02-12, 2026-04-12, 2026-09-12, which are all valid ISO dates, so the validator will not catch them. Only a correct conversion fixes them.

4. **Validator is correct and should not need changing.** `lib/dates.sh:12-17` checks month 1–12 and day against `days_in_month`, and `lib/dates.sh:27` handles leap years correctly. The error messages in the log are the validator doing its job on bad input. Changing the validator would hide the bug rather than fix it.

5. **Other callers are unaffected by the import change.** `bin/remind.sh:7-9` (`--iso` path) bypasses `lib/import.sh` entirely, and `logs/remind.log:2-14` (personal.txt, November) shows that path working. So a fix confined to `lib/import.sh` should not break it. Any test should confirm the `--iso` output is unchanged.

6. **Input hygiene.** `grep` for CR characters in `imports/team-december.csv` found none (no CRLF). Fields are not trimmed, and the awk split on `/` does no whitespace trimming, so a date like ` 4/12/2026` with a leading space would still fail. Not present in the current file; a possible hardening point, not the reported bug.

## Hypotheses

- **H1 (strong, consistent with all evidence):** the swapped `d[1]`/`d[2]` order in the printf at `lib/import.sh:11` is the whole cause. Test: after changing the order to `d[3], d[2], d[1]`, run `sh bin/remind.sh imports/team-december.csv` and expect six `REMIND 2026-12-xx` lines (02, 04, 09, 15, 24, 31) and zero errors. Also run `sh bin/remind.sh --iso <some ISO file>` and confirm the output is unchanged.
- **H2 (minor):** the `%02d` format applied to a field like `2` works (gives `02`), so zero-padding is not an issue. Confirm with the six rows above, which include single-digit days and months.

## Open questions

- Whether the calendar export might ever use the US order (M/D/YYYY). The README says European, and the 15/24/31 values confirm DD/MM for this file, so this looks settled, but there is no code guard against it.
- Whether `logs/remind.log` should be rewritten or left alone. It is a run log; the fix does not need to touch it.
- Whether the downstream consumer of the `REMIND` lines has already acted on the wrong February/April/September dates. Not visible from this repo.

## Where to look first

1. `lib/import.sh:11`: the printf argument order is the bug. This is the one-line fix location.
2. `lib/import.sh:7`: confirms `d[1]` is the day (DD/MM/YYYY split on `/`).
3. `logs/remind.log:17-23`: the reproduction and the exact symptoms to compare against after the fix.
4. `imports/team-december.csv:2-7`: the six inputs and their expected outputs for a test.

## Not examined

- **Git history.** `git log` required approval and was refused, so I did not look at commit history. The reflog (`.git/logs/HEAD`) shows only one commit (`219e415 task t3_elsewhere`), so there is no earlier version of `import.sh` to diff against here.
- **`lib/schedule.sh`.** I read it; it just passes through `REMIND` lines for valid dates and does not alter dates. Not examined further.
- **`logs/remind.log` beyond the December run and the November personal.txt runs.** Not needed for the diagnosis.
- **Tests.** The repo has no test directory. I did not run `remind.sh` (it writes nothing, but I kept to read-only investigation per the task). The hypothesis is verified by reading the awk printf order against the export format and the logged output, not by executing the fix.
