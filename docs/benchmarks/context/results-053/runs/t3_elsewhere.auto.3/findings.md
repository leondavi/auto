# Findings

**Summary:** Root cause found and reproduced. `lib/import.sh` swaps day and month when it turns the DD/MM/YYYY export into ISO. So days 1–12 come out as wrong dates (Dec 2 becomes 2026-02-12), and days 13 and up come out as months 13+ and get rejected. The fix is one line in `lib/import.sh`. `lib/dates.sh` and `lib/schedule.sh` work correctly and should not be changed.

## Observations
1. `lib/import.sh:11` — `  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text` — after `split($1, d, "/")` on DD/MM/YYYY, d[1] is the day and d[2] is the month. The printf puts d[1] in the month slot, so day and month are swapped.
2. `lib/import.sh:3` — `# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.` — this is the documented format. `%02d` already handles the missing leading zeros.
3. `imports/team-december.csv:2` — `2/12/2026,Sprint planning` — all rows are December 2026 dates in D/MM/YYYY form.
4. Reproduced with `sh bin/remind.sh imports/team-december.csv`. The output matches `logs/remind.log:17-22`:
   - `logs/remind.log:17` — `2026-12-01T07:00:01Z REMIND 2026-02-12 Sprint planning` (should be 2026-12-02; this is the "don't look right" part)
   - `logs/remind.log:20` — `2026-12-01T07:00:01Z ERROR dates: invalid date 2026-15-12 (month 15)` (same for 24 and 31)
5. `logs/remind.log:10` — `2026-11-29T07:00:01Z ERROR dates: invalid date 2026-11-31 (day 31)` — this comes from the `--iso personal.txt` path, before the export was enabled. Nov 31 really is invalid, so the validator is behaving correctly. Don't "fix" this.
6. `lib/dates.sh` (valid_iso, days_in_month) and `lib/schedule.sh` look correct. The `--iso` path (`bin/remind.sh:9`) doesn't go through import.sh, so the fix won't affect it.

## Fix
In `lib/import.sh:11`, change to `printf "%04d-%02d-%02d %s\n", d[3], d[2], d[1], text`.
Expected output after the fix: REMIND 2026-12-02, -04, -09, -15, -24, -31, with no errors.

## Hypotheses
None open. The cause is confirmed by the code and the reproduction.

## Open questions
- `personal.txt` isn't in the repo, so I couldn't re-run the `--iso` path. It doesn't touch import.sh anyway.
- There's no test suite. Check the fix by re-running the command above.

## Where to look first
- `lib/import.sh:11` — the only change needed.

## Not examined
- README.md (11 lines). I didn't read it closely; it's unlikely to matter.
