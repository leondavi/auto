# Findings

**Summary:** The CSV importer swaps day and month. The export writes DD/MM/YYYY, but `lib/import.sh` prints `d[1]` (the day) as the month. So days 13 and above are rejected as invalid months, and days 1–12 come out as the wrong date (for example 2/12 becomes 2026-02-12). The fix belongs in `lib/import.sh:11` only. `lib/dates.sh` is correct: it properly rejected 2026-11-31 on the `--iso` path, which already worked.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` — prints year, d[1], d[2]. With DD/MM/YYYY, d[1] is the day and d[2] is the month, so the order should be `d[3], d[2], d[1]`.
2. `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` — states the format. `%02d` already handles the missing leading zeros.
3. `imports/team-december.csv:2` — `2/12/2026,Sprint planning` — the dates are clearly day-first (`15/12/2026`, `31/12/2026`).
4. `logs/remind.log:17` — `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning` — the "don't look right" symptom (it should be 2026-12-02).
5. `logs/remind.log:20` — `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)` — the rejection symptom (the same happens for 24 and 31).
6. `logs/remind.log:10` — `2026-11-29T07:00:01Z ERROR dates: invalid date 2026-11-31 (day 31)` — this comes from the `--iso personal.txt` path (`bin/remind.sh:9`, which doesn't use import.sh). The validator correctly rejects a bad date in the input, so it is not a bug in the validator. Don't loosen `valid_iso`.

## Hypotheses
- The fix is to change line 11 to `d[3], d[2], d[1]`. To test it, run `sh bin/remind.sh imports/team-december.csv`. You should get 2026-12-02, 04, 09, 15, 24 and 31 with no errors. Some may be filtered by date in schedule.sh; check that.

## Open questions
- I didn't read the filtering logic in `lib/schedule.sh` (for example whether it drops past dates). The output count after the fix may depend on today's date (2026-12-17).
- `personal.txt` is not in the repo, so the `--iso` path can't be re-run.

## Where to look first
- `lib/import.sh:11` (the fix).
- `lib/schedule.sh`, to understand the expected output.

## Not examined
- `lib/schedule.sh` and `README.md`: not needed to find the cause.
- I didn't run anything (no repro.sh exists).
