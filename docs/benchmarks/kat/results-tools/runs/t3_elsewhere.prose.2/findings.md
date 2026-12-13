# Findings

**Summary:** The December calendar import swaps day and month. `lib/import.sh` converts the export's `DD/MM/YYYY` dates into ISO `YYYY-MM-DD` by writing the day field where the month belongs and the month field where the day belongs. Dates with day ≤ 12 come out as wrong but valid dates (e.g. `2/12/2026` becomes `2026-02-12`), and dates with day > 12 are rejected as invalid months (`15/12/2026` becomes `2026-15-12`). The fix belongs in `lib/import.sh`, line 11. The `--iso` path and the validator are not at fault.

## Observations

1. **The swap (root cause).** `lib/import.sh:11`:
   `    printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `split($1, d, "/")` on `DD/MM/YYYY` gives `d[1]` = day, `d[2]` = month, `d[3]` = year. The printf emits `d[1]` (day) in the month slot and `d[2]` (month) in the day slot. The comment on `lib/import.sh:3` says the export writes `DD/MM/YYYY`, and `README.md:8-9` says the same ("day/month/year"), so the format is documented and the code contradicts it.

2. **The log matches the swap exactly.** `logs/remind.log:17-22`:
   - `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning` (source `2/12/2026`, should be 2026-12-02)
   - `2026-12-01T07:00:01Z REMIND 2026-04-12 Dentist` (source `4/12/2026`, should be 2026-12-04)
   - `2026-12-01T07:00:01Z REMIND 2026-09-12 Quarterly review` (source `9/12/2026`, should be 2026-12-09)
   - `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)` (source `15/12/2026`)
   - `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-24-12 (month 24)` (source `24/12/2026`)
   - `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-31-12 (month 31)` (source `31/12/2026`)
   The three "REMIND" lines are the wrong-but-valid ones ("don't look right"). The three ERROR lines are the rejected ones ("rejected as invalid dates"). Those are exactly the six rows in `imports/team-december.csv:2-7`.

3. **Source data** `imports/team-december.csv:1-7`: header `date,text`, then six rows. Days and months have no leading zeros in some rows (`2/12`, `4/12`, `9/12`), which `%02d` handles. There are no CR characters in the file (checked with a grep for `\r`: 0 matches).

4. **Validator is correct as far as it goes.** `lib/dates.sh:5-20` (`valid_iso`) checks the pattern, month 1-12, and day against `days_in_month` (`lib/dates.sh:23-29`, leap-year logic looks right). It is what rejects the six swapped values (`month 15`, `month 24`, `month 31`). Its errors go to stderr as `ERROR dates: ...`. Once the import is fixed, the valid values should pass with no change to this file.

5. **Schedule step is a pass-through.** `lib/schedule.sh:4-10` reads `YYYY-MM-DD text` lines, validates each with `valid_iso`, and prints `REMIND <date> <text>`. It does not reinterpret dates.

6. **Entry point.** `bin/remind.sh:7-12`: `--iso` mode runs `cat "$@" | sh lib/schedule.sh` and skips `import.sh`. The default mode runs `import.sh` first. So any change to `import.sh` cannot affect `--iso` callers. That is the "don't break what works" boundary.

7. **Earlier logs are clean.** `logs/remind.log:1-14` are `--iso personal.txt` runs from 2026-11-27 to 2026-11-30. They include a deliberate-looking invalid date (`2026-11-31`, line 10), which the validator correctly rejects. Nothing there uses the import path, so there is no pre-December evidence of the import working or failing.

8. **Timing.** `logs/remind.log:15` says the export was enabled on 2026-12-01, the same day the first import run happened (line 16). That fits the report.

## Hypotheses

- **H1 (primary, strongly supported by the log):** swapping the month and day in the `printf` on `lib/import.sh:11` is the whole cause. Expected fix: `printf "%04d-%02d-%02d %s\n", d[3], d[2], d[1], text`.
  - *Test:* run `sh bin/remind.sh imports/team-december.csv` against a temporary copy or after the fix. Expect `REMIND 2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`, and zero errors.
  - *Regression test:* run `sh bin/remind.sh --iso <file>` on an ISO file before and after the change and diff the outputs. They should be identical.
- **H2 (weak, unlikely):** a different input format might appear in other exports, such as `MM/DD` or ISO. The README only documents `DD/MM/YYYY`, so no change is needed unless that is confirmed.

## Open questions

- Is `DD/MM/YYYY` the right assumption for all exports? The README says so, and the swapped results are consistent with the data being day-first (`15/12`, `24/12`, `31/12` are only valid as day-first). So this is probably settled.
- Were any entries in the earlier, pre-December exports imported with the same bug? The log shows no import run before 2026-12-01, so this cannot be checked from the logs.
- Does the team want `import.sh` to fail loudly when a row has no date, or keep the current behaviour? `lib/import.sh:8` only warns on stderr and skips the line. This is not part of the reported bug.

## Where to look first

1. `lib/import.sh:11` - the swapped `printf` argument order. This is the fix location.
2. `imports/team-december.csv:2-7` - the six rows that show the swap, usable as test input.
3. `logs/remind.log:15-23` - the 2026-12-01 run, with the exact bad output.
4. `README.md:8-9` - confirms the export is day/month/year, so the code is what is wrong.
5. `bin/remind.sh:7-12` - confirms `--iso` bypasses `import.sh`, so the fix cannot affect it.

## Not examined

- **Git history** (`.git/logs/HEAD`, `.git/objects`). I did not check which commit introduced the swap or whether `import.sh` changed recently. `git` commands were outside the allowed set for this run. The history might show whether the swap is a recent regression or was always there.
- **Other exports under `imports/`.** The glob in `README.md:5` is `imports/*.csv`, but the only file present is `team-december.csv`. I did not check whether other exports exist elsewhere.
- **Test files.** None are in the repo. I did not run the scripts, because only read and search commands were permitted. The hypotheses above are from reading the code and matching the log by hand, not from a run.
