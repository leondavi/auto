# Findings for the next agent

## Summary

The bug is a day/month swap in the calendar import. `lib/import.sh` reads the export's dates as day/month/year (as the README and the file's own comment say) but writes them back out as year-month-day in the wrong order. Every calendar entry therefore gets its day and month exchanged. Entries whose day is 13 or higher become invalid and are rejected (the log's "month 15/24/31" errors). Entries whose day is 12 or lower are accepted silently with the wrong date, which is the "don't look right" symptom. The fix belongs in `lib/import.sh`, line 11. No repository files were changed.

## Observations

1. **The swap is in the import's output format line** — `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   The input is `DD/MM/YYYY`, so `d[1]` is the day and `d[2]` is the month. The output puts `d[1]` in the month slot and `d[2]` in the day slot. The correct order is `d[3], d[2], d[1]`.

2. **The input format is documented as day-first** — `lib/import.sh:3`:
   `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
   Also `README.md:8`: `Calendar exports come from the team calendar, which writes dates the European` / `way (day/month/year).` So the parsing assumption on line 7 is right; only the reassembly on line 11 is wrong.

3. **The log confirms the swap** — `logs/remind.log:17-22`:
   - `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning` — source `2/12/2026` (2 Dec). Output month=02, day=12.
   - `REMIND 2026-04-12 Dentist` — source `4/12/2026` (4 Dec).
   - `REMIND 2026-09-12 Quarterly review` — source `9/12/2026` (9 Dec).
   - `ERROR dates: invalid date 2026-15-12 (month 15)` — source `15/12/2026` (15 Dec).
   - `ERROR dates: invalid date 2026-24-12 (month 24)` — source `24/12/2026` (24 Dec).
   - `ERROR dates: invalid date 2026-31-12 (month 31)` — source `31/12/2026` (31 Dec).
   The first three are valid-looking but wrong. The last three are the rejected ones.

4. **Source CSV** — `imports/team-december.csv:2-7`, six rows: `2/12/2026`, `4/12/2026`, `9/12/2026`, `15/12/2026`, `24/12/2026`, `31/12/2026`, all day-first. Expected corrected ISO output: `2026-12-02`, `2026-12-04`, `2026-12-09`, `2026-12-15`, `2026-12-24`, `2026-12-31`. That is six reminders, zero errors. The log's "3 reminders, 3 errors" matches the current buggy behaviour.

5. **The validator is probably fine** — `lib/dates.sh:10-18` splits `YYYY-MM-DD`, strips leading zeros, checks month 1–12 and day against `days_in_month`. It correctly rejects `2026-15-12` etc. It only sees the already-swapped string, so it cannot detect the swap. Leave it alone.

6. **The `--iso` path is not affected** — `bin/remind.sh:7-9`: `--iso` skips `lib/import.sh` and goes straight to `lib/schedule.sh`. The personal reminders in `logs/remind.log:1-14` (Nov) use that path and are correct. A fix in `import.sh` should not change them. The `2026-11-31` error at `logs/remind.log:10` is a genuine bad input in the personal file, not caused by the import.

7. **Silent wrong dates are the bigger risk** — `lib/schedule.sh:8-9` drops invalid dates with only a stderr message and prints valid ones with no sign they were transformed. Nothing else in the pipeline checks the day/month order, so the fix must be in the import mapping.

## Hypotheses

- **H1 (strong):** swapping `d[1]` and `d[2]` on `lib/import.sh:11` causes all the symptoms. To test: run `sh lib/import.sh imports/team-december.csv` and check the output dates against the CSV. Currently `2/12/2026` becomes `2026-02-12`; after the fix it should be `2026-12-02`. Also run `sh bin/remind.sh imports/team-december.csv` and confirm six REMIND lines and no ERROR lines.
- **H2 (weak, probably not the cause):** `imports/team-december.csv` may have CRLF line endings or stray whitespace. `sed`/`od` would show this, but the log's output shows no trailing-text artefacts, so this looks unlikely.

## Open questions

- Is the export ever in ISO or US (month/day) format? The README and header comment both say day-first, and the sample file agrees, so a fix that assumes day-first should be fine. But if other exports exist elsewhere, they were not checked.
- Do any reminder files already produced from this export (under `logs/` or elsewhere) need to be corrected? I only looked at `logs/remind.log`. The log shows only `REMIND` lines, not any saved output.
- The `2026-12-01` run used `sh bin/remind.sh imports/team-december.csv` (no `--iso`), so it went through `import.sh`. I did not check whether any other caller uses `import.sh`.

## Where to look first

1. `lib/import.sh:11` — the field order in the `printf`. This is the fix.
2. `lib/import.sh:3` and `README.md:8-9` — confirm the intended input order (day-first).
3. `logs/remind.log:15-23` — the December run and its output, to compare against after the fix.
4. `imports/team-december.csv` — the test input; expected output is listed in Observation 4.

## Not examined

- `.git` history beyond the single commit `57e52cd task t3_elsewhere`. I did not check for earlier versions of `import.sh`, since the repository has only one commit.
- The rest of the `logs/remind.log` past line 23, which may hold later runs. I read only the lines that were needed.
- No commands were run. The tooling for this task (only file reads and searches) did not need any, and the analysis was done by reading the code, the log and the CSV directly. The hypotheses above are therefore untested by execution.
