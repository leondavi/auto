# Findings: December calendar import produces wrong dates

## Summary

The root cause is a day/month swap in the CSV-to-ISO conversion in `lib/import.sh`. The awk `printf` passes the day and month fields in the wrong order, so every DD/MM date is emitted as YYYY-MM-DD with month and day exchanged. Dates whose day is 12 or less come out as valid but wrong dates (e.g. 2/12/2026 becomes 2026-02-12). Dates whose day is 13 or more put the day into the month slot and get rejected as invalid months. The `--iso` path and the validator (`lib/dates.sh`) are not at fault. I reproduced the bug with the current code; I made no changes.

## Observations

1. **Wrong field order in the printf (the cause).** `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   The export is DD/MM/YYYY (README.md:8-9 says "day/month/year"; `lib/import.sh:3` says "DD/MM/YYYY"). `d[1]` is the day and `d[2]` is the month, so the output should be `d[3], d[2], d[1]`. The current order writes `d[1]` (day) into the month slot and `d[2]` (month) into the day slot.

2. **Reproduced output.** `sh lib/import.sh imports/team-december.csv` prints:
   ```
   2026-02-12 Sprint planning      (input 2/12/2026  -> should be 2026-12-02)
   2026-04-12 Dentist              (input 4/12/2026  -> should be 2026-12-04)
   2026-09-12 Quarterly review     (input 9/12/2026  -> should be 2026-12-09)
   2026-15-12 Office party         (input 15/12/2026 -> should be 2026-12-15)
   2026-24-12 Send gifts           (input 24/12/2026 -> should be 2026-12-24)
   2026-31-12 Year-end backups     (input 31/12/2026 -> should be 2026-12-31)
   ```
   Running `sh bin/remind.sh imports/team-december.csv` gives 3 REMIND lines (wrong dates, Feb/Apr/Sep) and 3 errors (`invalid date 2026-15-12 (month 15)`, `2026-24-12 (month 24)`, `2026-31-12 (month 31)`). This matches the last block of `logs/remind.log` (lines 15-23) exactly.

3. **Log matches the bug.** `logs/remind.log:17-22`: the `REMIND 2026-02-12 Sprint planning`, `REMIND 2026-04-12 Dentist`, `REMIND 2026-09-12 Quarterly review` lines are the valid-but-wrong outputs ("don't look right"). The three `ERROR dates: invalid date 2026-15-12/24-12/31-12 (month ...)` lines are the rejected ones ("rejected as invalid dates"). Line 15 says the export was enabled on 2026-12-01 at 07:00.

4. **The validator is correct for ISO input.** `lib/dates.sh:5-20` (`valid_iso`) rejects month 15/24/31 with the message seen in the log, and accepts real dates. It is not the bug; it is doing its job on the already-swapped input. The old November entries in the log (lines 2-14, `--iso personal.txt`) show that the ISO path was working before the export was switched on.

5. **The `--iso` path bypasses import.** `bin/remind.sh:7-9`: `--iso` runs `cat "$@" | sh lib/schedule.sh` and skips `import.sh` entirely. So a fix in `import.sh` cannot change ISO behaviour. This is the reason "without breaking anything that already works" should be easy to satisfy.

6. **Text handling looks right.** `lib/import.sh:10` (`sub(/^[^,]*,/, "", text)` on `$0`) keeps everything after the first comma, so commas inside the entry text survive. `lib/import.sh:5` skips the header when `$1 == "date"` on FNR 1 of each file. `lib/schedule.sh:6-7` splits on the first space and keeps the rest. None of these are involved in the reported symptoms.

7. **Date-only fields.** `lib/import.sh:7-8` splits `$1` on `/` and skips rows that don't have three parts, logging to stderr. The export has no other formats in the sample, so this path was not exercised.

## Hypotheses

- **H1 (primary, strongly supported by reproduction):** swapped `d[1]` / `d[2]` in `lib/import.sh:11`. Test: change the argument order to `d[3], d[2], d[1]` and re-run `sh lib/import.sh imports/team-december.csv`. Expected output: `2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`. All six should then pass `valid_iso`.
- **H2 (likely no-op, to verify):** awk's `%02d` on strings with a leading zero (e.g. `"08"`) could be read as octal by some awk implementations. The sample has no leading zeros, and the README says days/months may lack them. A test with `08/12/2026` and `01/09/2026` would settle it on this machine's awk. If it's a problem, `d[x] + 0` forces numeric conversion.
- **H3 (to check):** CSV lines with CRLF endings would leave a `\r` in the text field. My `cat -A` check failed because of the tool's shell restrictions, so I have not confirmed the file's line endings. The output of the awk run showed no visible `\r`, which suggests LF endings. Worth a `od -c | head` check if the fixer wants to be thorough.

## Open questions

- Does the team want the wrong REMIND lines already emitted on 2026-12-01 (`logs/remind.log:17-19`) to be retracted or corrected? The log is append-only history, so this is a judgment call for the second agent, and I did not touch it.
- Is there any downstream consumer of the reminder output that already expects the wrong dates? Nothing in the repo references the output, so I can't tell from here.
- No tests exist in the repo. The second agent should check the six expected dates above by hand, and check that the `--iso` path still produces the November lines in the log, since that is the "must not break" requirement.

## Where to look first

1. `lib/import.sh:11`: the single line to change. Swap the order to `d[3], d[2], d[1]`.
2. `logs/remind.log:15-23`: the failing run, for before/after comparison.
3. `imports/team-december.csv`: the six input rows, with expected ISO dates listed under Hypotheses H1.
4. `bin/remind.sh:7-11`: confirms the `--iso` path bypasses `import.sh`, so the fix is isolated to the CSV path.

## Not examined

- `.git` history beyond the single commit `5661e09 task t3_elsewhere`. There is no earlier version to diff against.
- Behaviour on other awk implementations (only the system awk on this macOS machine was run).
- CRLF line endings in the CSV (see H3). My `cat -A` attempt was refused by the shell tool, and the subsequent grep used quoted escapes that the tool would not run.
- No file in the repository was modified. The only file written is this `findings.md`.
