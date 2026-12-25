# Findings: December calendar reminders broken

## Summary

The team calendar export (`imports/team-december.csv`, DD/MM/YYYY) is converted to ISO by `lib/import.sh`, which swaps day and month. That causes both symptoms: entries whose day is 13 or later become "invalid month" errors, and entries whose day is 12 or lower come out with the wrong date (e.g. 2/12/2026 becomes 2026-02-12 instead of 2026-12-02). The bug is in the one `printf` in `lib/import.sh`; the ISO path (`--iso`, used for `personal.txt`) does not go through it and was working.

## Observations

1. **Root cause, month/day swap** — `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   The comment at `lib/import.sh:3` says the export writes DD/MM/YYYY, so `d[1]` is the day and `d[2]` is the month. The output format is YYYY-MM-DD, so it should be `d[3], d[2], d[1]`. The current order puts the day in the month slot and the month in the day slot.

2. **Log confirms the swap** — `logs/remind.log:17-22` (2026-12-01 run):
   - `REMIND 2026-02-12 Sprint planning` (source `2/12/2026`, should be 2026-12-02)
   - `REMIND 2026-04-12 Dentist` (source `4/12/2026`, should be 2026-12-04)
   - `REMIND 2026-09-12 Quarterly review` (source `9/12/2026`, should be 2026-12-09)
   - `ERROR dates: invalid date 2026-15-12 (month 15)` (source `15/12/2026`)
   - `ERROR dates: invalid date 2026-24-12 (month 24)` (source `24/12/2026`)
   - `ERROR dates: invalid date 2026-31-12 (month 31)` (source `31/12/2026`)
   - Summary line: `done: 3 reminders, 3 errors`.
   The three that "came out" are exactly the ones with day <= 12, and the three rejected are exactly the ones with day > 12. This matches the report.

3. **Input** — `imports/team-december.csv:1-7`: header `date,text`, then six rows, all `D/M/2026` (e.g. `2/12/2026,Sprint planning`, `31/12/2026,Year-end backups`). Days and months have no leading zeros in some rows; `%02d` in awk handles that.

4. **Validator is not the problem** — `lib/dates.sh:5-20` (`valid_iso`) correctly rejects the swapped values it is given (month 15/24/31). It only sees the wrong ISO strings produced upstream. `lib/dates.sh:11` strips one leading zero with `m=${m#0}`, which is fine for `01`–`09`.

5. **Downstream is a pass-through** — `lib/schedule.sh:8-9` prints `REMIND <date> <text>` for any date that validates. No change needed here.

6. **Entry point** — `bin/remind.sh:7-11`: `--iso` runs `lib/schedule.sh` directly on the input; otherwise it runs `lib/import.sh` first. So the personal (ISO) path does not touch the buggy code. Keep that path untouched when fixing.

7. **Expected output for the current CSV after a correct fix** (for verification): 2026-12-02 Sprint planning; 2026-12-04 Dentist; 2026-12-09 Quarterly review; 2026-12-15 Office party; 2026-12-24 Send gifts; 2026-12-31 Year-end backups. Zero errors.

8. **Git state** — single commit `dca6418 task t3_elsewhere`; working tree was clean at start. No history to compare against.

## Hypotheses

- **H1 (strong, supported by log arithmetic):** The fix is to change the field order in `lib/import.sh:11` to `d[3], d[2], d[1]`. Test: run `sh bin/remind.sh imports/team-december.csv` and check that the six dates above come out, with no stderr errors. Then run `sh bin/remind.sh --iso <personal file>` and compare with the pre-change output to confirm nothing else moved.
- **H2 (minor, not seen in data):** Rows with a single-digit day and month (e.g. `2/3/2026`) may need zero-padding; `%02d` already handles this, so probably fine. Test with a row like `5/9/2026` after the fix.
- **H3 (unverified):** CRLF line endings would leave a trailing `\r` on the text field. The file viewer showed no sign of it, but I did not check bytes. Test with `grep -c $'\r'`-style check or `od`, if needed.

## Open questions

- Whether the CSV exports ever use MM/DD/YYYY (US style). The README (`README.md:8-9`) says European day/month/year, and the log's `2026-15-12` errors only make sense under DD/MM, so this is probably settled, but no other export file exists to confirm.
- Whether the log's earlier `personal.txt` runs (2026-11-27 to 2026-11-30) are the only ISO inputs. Those lines are correct, so the ISO path is evidently fine.
- Whether anything downstream already consumed the wrong 2026-02-12 / 2026-04-12 / 2026-09-12 reminders. The log shows they were emitted at 07:00:01Z on 2026-12-01; their consumers are not in this repo.

## Where to look first

1. `lib/import.sh:11` — the field order in the `printf`. This is the fix.
2. `logs/remind.log:15-23` — the 2026-12-01 run that shows the symptoms.
3. `README.md:8-10` — documents the DD/MM/YYYY format the importer must honour.

## Not examined

- `.git` history beyond the single commit: only one commit exists, so there is nothing to diff.
- Whether any tests exist: none appear in the file listing.
- Byte-level content of the CSV (line endings, BOM, trailing whitespace): not checked; see H3.
- `logs/` other than `remind.log`: only one log file exists.
- No files in the repository were modified. No commands were run; findings come from reading the files.
