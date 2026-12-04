# Findings: December calendar reminders

## Summary

The team calendar export is `DD/MM/YYYY`, but `lib/import.sh` writes the ISO date with day and month swapped (`YYYY-DD-MM`). That single `printf` explains both symptoms: days 1–12 come out as valid but wrong dates (2 Dec becomes 12 Feb), and days 13–31 are rejected as an invalid month (15 Dec becomes month 15). The fix belongs in `lib/import.sh:11`. I re-ran the pipeline and confirmed that swapping the two fields gives the correct six December reminders with no errors. No repository file was changed; the only file written is `findings.md`.

## Observations

1. **Root cause: field order in the output printf.** `lib/import.sh:11`:
   `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `d[1]` is the day and `d[2]` is the month, because `lib/import.sh:7` reads `n = split($1, d, "/")` from a `DD/MM/YYYY` field. The README spec agrees: `README.md:8-9` says "Calendar exports come from the team calendar, which writes dates the European way (day/month/year)." The output needs year, month, day, so it should be `d[3], d[2], d[1]`.

2. **Reproduced today.** `sh bin/remind.sh imports/team-december.csv` prints:
   ```
   REMIND 2026-02-12 Sprint planning
   REMIND 2026-04-12 Dentist
   REMIND 2026-09-12 Quarterly review
   ERROR dates: invalid date 2026-15-12 (month 15)
   ERROR dates: invalid date 2026-24-12 (month 24)
   ERROR dates: invalid date 2026-31-12 (month 31)
   ```
   `sh lib/import.sh imports/team-december.csv` shows the same wrong ISO strings (`2026-02-12 Sprint planning` … `2026-31-12 Year-end backups`), so the defect is upstream of `schedule.sh`.

3. **Source rows** (`imports/team-december.csv:2-7`):
   ```
   2/12/2026,Sprint planning
   4/12/2026,Dentist
   9/12/2026,Quarterly review
   15/12/2026,Office party
   24/12/2026,Send gifts
   31/12/2026,Year-end backups
   ```
   The correct dates are 2026-12-02, 2026-12-04, 2026-12-09, 2026-12-15, 2026-12-24, 2026-12-31.

4. **Verified fix, read-only.** Running the same awk program with `d[3], d[2], d[1]` inline, piped into `sh lib/schedule.sh`, gives:
   ```
   REMIND 2026-12-02 Sprint planning
   REMIND 2026-12-04 Dentist
   REMIND 2026-12-09 Quarterly review
   REMIND 2026-12-15 Office party
   REMIND 2026-12-24 Send gifts
   REMIND 2026-12-31 Year-end backups
   ```
   with exit 0 and no `ERROR` lines.

5. **The log matches the bug exactly.** `logs/remind.log:15-23` is the 2026-12-01 run: `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning`, the two other wrong `REMIND` lines, three `ERROR dates: invalid date 2026-{15,24,31}-12` lines, and `done: 3 reminders, 3 errors`. Note that the 2 Dec and 4 Dec reminders were never emitted, and the 9 Dec one went out wrong.

6. **The validator is correct; do not change it.** `lib/dates.sh:12-13` (`if [ "$m" -lt 1 ] || [ "$m" -gt 12 ]`) rejects month 15/24/31 correctly, and `lib/dates.sh:16-17` checks days per month. The error messages describe the malformed string they receive. The bug is the input swap, not validation.

7. **The `--iso` path is unaffected.** `bin/remind.sh:7-9` pipes `--iso` input straight into `lib/schedule.sh` and never calls `import.sh`. The personal runs in `logs/remind.log:1-14` therefore do not depend on the bug, and a change limited to `lib/import.sh` should leave them byte-identical.

8. **Other checks, all fine.** `imports/team-december.csv` has plain LF line endings (I did not confirm this byte-by-byte; `cat -A` was rejected by the sandbox). The header `date,text` is skipped at `lib/import.sh:5`. Text with commas survives because of `sub(/^[^,]*,/, "", text)` at `lib/import.sh:10`. `%02d` pads single-digit days/months, as the README anticipates.

9. **Unrelated, pre-existing error.** `logs/remind.log:10` shows `ERROR dates: invalid date 2026-11-31 (day 31)` from the `--iso personal.txt` run. November has 30 days, so this is a genuinely bad entry in personal data, not part of this bug. `personal.txt` is not in the repo.

## Hypotheses

- **H1 (main, confirmed by test):** swapping `d[1]` and `d[2]` in `lib/import.sh:11` to `d[3], d[2], d[1]` fixes both symptoms. To verify it in place, change that line and run `sh bin/remind.sh imports/team-december.csv`. Expect the six `REMIND 2026-12-…` lines in Observation 4 and no `ERROR` lines.
- **H2 (regression check):** the `--iso` path is unchanged. Before and after the edit, run `sh bin/remind.sh --iso <some valid ISO file>` and diff the output. It should be identical. Also run a mixed-day case such as `2/1/2026` (2 January) to confirm single-digit fields still pad (`%02d`).

## Open questions

- **Is every export DD/MM/YYYY?** The README says the team calendar uses day/month/year, and I saw only one file. A US-style (MM/DD) export would be mis-converted by the fix. I cannot check that from this folder.
- **Did anything act on the wrong dates?** The log records only `REMIND` lines. I cannot tell whether a downstream consumer sent or stored the wrong 2026-02-12 / 2026-04-12 / 2026-09-12 reminders.
- **Should the log be corrected?** Logs record past runs. I suggest leaving `logs/remind.log` alone and noting the bad runs in the fix's commit message. This is a judgement call for the user.

## Where to look first

- `lib/import.sh:11` — the one line to change (field order). It is the only place `d[1]` and `d[2]` are used for output.
- `lib/import.sh:7` — `split($1, d, "/")`, which sets day = `d[1]` and month = `d[2]`. This confirms the intended order.
- `README.md:8-10` — documents the export as day/month/year; the code should match this.
- `logs/remind.log:15-23` — the failing December run, for before/after comparison.
- `lib/dates.sh:5-20` — the validator. It is correct and should not change.

## Not examined

- **`lib/schedule.sh` in depth.** I read it, and it just reads `YYYY-MM-DD text` lines and calls `valid_iso`. It is not involved in the bug.
- **Git history.** `git log` shows only one commit (`b3408a4 task t3_elsewhere`), so there is no history to show when the swap was introduced.
- **Line endings and hidden bytes in the CSV.** `cat -A` was blocked by the sandbox. A `file` or `od -c` check would settle it, but the awk parse shows the fields are clean.
- **Test suite.** None exists in the repo; verification must be done by running the pipeline as above.
