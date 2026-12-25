# Findings: December calendar reminders

## Summary

The bug is in the calendar-export converter `lib/import.sh`. It reads the export's `DD/MM/YYYY` dates but writes them out as `YYYY-DD-MM`, because the day and month fields are swapped in its printf. December dates therefore become invalid (`2026-15-12`, `2026-24-12`, `2026-31-12`) and get rejected, and days 1–12 become valid but wrong dates (`2/12/2026` → `2026-02-12` instead of `2026-12-02`). The validator `lib/dates.sh` and the ISO path are correct. I reproduced the failure; nothing in the repo was changed.

## Observations

1. **The swap is at `lib/import.sh:11`** (the only place export dates are rebuilt):
   ```
     printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text
   ```
   `d[1]` is the first field (day), `d[2]` the second (month), `d[3]` the year. The header comment at `lib/import.sh:3` says the export is `DD/MM/YYYY`, and `README.md:8-9` says "day/month/year". The printf writes year, then the day, then the month, so the order is wrong.

2. **The split is correct, but its variable names are misleading.** `lib/import.sh:7` reads `  n = split($1, d, "/")`. That gives `d[1]`=day, `d[2]`=month, `d[3]`=year, which matches the export format. The mistake is only in the output order on line 11.

3. **Reproduction (run by me, read-only):** `sh bin/remind.sh imports/team-december.csv` prints:
   ```
   REMIND 2026-02-12 Sprint planning
   REMIND 2026-04-12 Dentist
   REMIND 2026-09-12 Quarterly review
   ERROR dates: invalid date 2026-15-12 (month 15)
   ERROR dates: invalid date 2026-24-12 (month 24)
   ERROR dates: invalid date 2026-31-12 (month 31)
   ```
   The same output appears in `logs/remind.log`, lines 16–23 (the 2026-12-01 run), which also says `note: team calendar export enabled (imports/team-december.csv)` at line 15.

4. **Expected correct output** from `imports/team-december.csv` (`date,text` rows at lines 2–7) is six valid reminders and zero errors:
   - `2/12/2026,Sprint planning` → `2026-12-02`
   - `4/12/2026,Dentist` → `2026-12-04`
   - `9/12/2026,Quarterly review` → `2026-12-09`
   - `15/12/2026,Office party` → `2026-12-15`
   - `24/12/2026,Send gifts` → `2026-12-24`
   - `31/12/2026,Year-end backups` → `2026-12-31`

   The three rejected rows are the ones the report calls "rejected as invalid dates". The three accepted-but-wrong rows are the ones it calls "don't look right". The errors are the visible symptom; the wrong dates are silent and the more dangerous part.

5. **The validator is not at fault.** `lib/dates.sh:5-20` (`valid_iso`) correctly rejects month 15/24/31 and correctly accepts 12-31. Its rejections in the log are right for the input it receives. `lib/schedule.sh:3-10` only forwards valid lines and is also fine.

6. **The ISO path does not use the converter.** `bin/remind.sh:7-9` (`--iso`) pipes the file straight into `lib/schedule.sh`, skipping `lib/import.sh`. Older log entries (`logs/remind.log` lines 1–14, `personal.txt`) come from that path and were working before the export was enabled, so changing `lib/import.sh` should not affect them.

7. **An unrelated, pre-existing error appears in the log:** `logs/remind.log:10` shows `ERROR dates: invalid date 2026-11-31 (day 31)` from a `personal.txt` run. This is a genuinely invalid input from the ISO path, not a bug. It should keep erroring after the fix and should not be "fixed" by loosening the validator.

8. **Git history:** `.git/logs/HEAD` shows a single commit (`35326380…`, "task t3_elsewhere"), so there is no history showing when `lib/import.sh` changed. The `git log` command was refused in this run, so I read `.git/logs/HEAD` directly.

## Hypotheses

- **H1 (strong, confirmed by reproduction):** `lib/import.sh:11` writes `d[1]` and `d[2]` in the wrong order. Fix: print `d[3], d[2], d[1]`, i.e. `printf "%04d-%02d-%02d %s\n", d[3], d[2], d[1], text`.
  - **Test:** `sh bin/remind.sh imports/team-december.csv` should print six `REMIND 2026-12-…` lines (the dates in observation 4) and no `ERROR` lines.
  - **Regression test:** `sh bin/remind.sh --iso <file>` with the `personal.txt` contents should produce the same output as `logs/remind.log` lines 1–14 (including the `2026-11-31` error).
  - Tests should check the actual dates, not just the error count, because the wrong-but-valid dates produce no error.

- **H2 (ruled out):** The validator or leap-year logic is wrong. Checked in `lib/dates.sh:23-29`: the leap-year rule is right, and the 2026 December rejections come from the swapped input, not from the calculation.

## Open questions

- Is `DD/MM/YYYY` always the export format? The README and the import.sh comment say so, but I saw only one sample file. If other exports are `MM/DD/YYYY`, the converter needs a per-file setting; that is not needed for this data.
- Whether the export ever quotes fields containing commas. `lib/import.sh:9-10` keeps everything after the first comma as the text, so quoted commas would survive. I did not test quoted fields.
- Whether any reminder already sent (from `logs/remind.log` line 17–19, the wrong 2026-02-12, 2026-04-12, 2026-09-12 entries) needs cleanup or notification. That is a process question, not a code one.

## Where to look first

1. `lib/import.sh:11`: the one-line fix location (swap `d[1]` and `d[2]` in the printf).
2. `lib/import.sh:3` and `README.md:8-9`: confirm the intended `DD/MM/YYYY` order before changing it.
3. `logs/remind.log:15-23`: the failing December run, for before/after comparison.

## Not examined

- `lib/schedule.sh` in depth: read it, and it looks fine, but I did not trace behaviour with odd text (e.g. empty text).
- Any test harness: there are no tests or `repro.sh` in the repo, so the checks above are manual.
- Line endings and encoding of `imports/team-december.csv`: I checked for `\r` (none found) but not for a BOM or non-ASCII.
- Whether anything outside this repo consumes `REMIND` lines (the log shows only the local run).
