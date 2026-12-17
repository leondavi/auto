# Findings

**Summary:** The CSV importer swaps day and month. The export writes DD/MM/YYYY, but `lib/import.sh` prints the fields as YYYY-DD-MM. Days 1–12 come out as wrong dates (for example 2 Dec becomes 2026-02-12), and days 13 and later are rejected as invalid months. The fix belongs in `lib/import.sh` only. The validator and scheduler are correct.

## Observations
1. `lib/import.sh:11`: `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`. After `split($1, d, "/")` on DD/MM/YYYY, `d[1]` is the day and `d[2]` is the month. So this line prints YYYY-DD-MM.
2. `lib/import.sh:3` documents the format: `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.`
3. `imports/team-december.csv:2`: `2/12/2026,Sprint planning`. In `logs/remind.log:17` it comes out as `REMIND 2026-02-12 Sprint planning`. The date is wrong and no error is reported (this is the "don't look right" part).
4. `logs/remind.log:20`: `ERROR dates: invalid date 2026-15-12 (month 15)`. The same happens at lines 21 and 22 for 24/12 and 31/12. This is the "rejected as invalid" part.
5. `lib/dates.sh` (`valid_iso`, `days_in_month`) and `lib/schedule.sh` work correctly. The `--iso` path (`bin/remind.sh:9`) skips import.sh, which is why runs before December were fine. `logs/remind.log:10` (`invalid date 2026-11-31`) is a genuine bad date in personal.txt, not a bug.

## Hypotheses
Proven by reading the code and matching the log. Fix: at `lib/import.sh:11`, swap the arguments to `d[3], d[2], d[1]`. Test: `sh bin/remind.sh imports/team-december.csv`. Expected output is six lines, 2026-12-02, -04, -09, -15, -24 and -31, with no errors. Also confirm that `--iso` behaviour is unchanged.

## Open questions
- `personal.txt` (used in the log) is not in the repo, so the `--iso` path cannot be regression-tested with that file. Use a small ad-hoc file instead.
- Optional hardening: trim CR/whitespace in case the export has CRLF line endings. The current CSV has none.

## Where to look first
- `lib/import.sh`: the only place that needs to change.

## Not examined
- Nothing else. I did not run any commands; the conclusions come from reading the code and the log.
