# Findings: December calendar reminders

## Summary

The team calendar export is DD/MM/YYYY, but `lib/import.sh` reads the first field as the month and the second as the day. Every export date with day ≤ 12 comes out with day and month swapped (valid but wrong, e.g. `2/12/2026` → `2026-02-12`). Every date with day > 12 comes out as an impossible month (`15/12/2026` → `2026-15-12`) and is rejected by `lib/dates.sh`. The fault is in `lib/import.sh`, one line. I reproduced both symptoms by running the scripts; I did not change any repo file.

## Observations

1. **Root cause: swapped field order in the awk printf.** `lib/import.sh:11`:
   `printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text`
   `d[1]` is the day in a DD/MM/YYYY string, but it is printed in the month slot, and `d[2]` (the month) goes in the day slot. Ordering should be year, month = `d[2]`, day = `d[1]`.

2. **The input format is stated in three places, all DD/MM/YYYY.**
   - `README.md:8-9`: "Calendar exports come from the team calendar, which writes dates the European way (day/month/year). `lib/import.sh` converts them to ISO dates"
   - `lib/import.sh:3`: "The export writes dates as DD/MM/YYYY; days and months may lack a leading zero."
   - `imports/team-december.csv:2`: `2/12/2026,Sprint planning` (and rows 3–7: `4/12/2026`, `9/12/2026`, `15/12/2026`, `24/12/2026`, `31/12/2026`).

3. **Reproduction (run in this repo, exit 0):**
   `sh lib/import.sh imports/team-december.csv` prints:
   ```
   2026-02-12 Sprint planning
   2026-04-12 Dentist
   2026-09-12 Quarterly review
   2026-15-12 Office party
   2026-24-12 Send gifts
   2026-31-12 Year-end backups
   ```
   `sh bin/remind.sh imports/team-december.csv` then prints three wrong-but-valid REMIND lines (`2026-02-12`, `2026-04-12`, `2026-09-12`) and three `ERROR dates: invalid date ... (month 15/24/31)` lines. This matches `logs/remind.log` lines for 2026-12-01 exactly.

4. **The log confirms the same pattern.** `logs/remind.log:` (2026-12-01 entries): `REMIND 2026-02-12 Sprint planning`, `REMIND 2026-04-12 Dentist`, `REMIND 2026-09-12 Quarterly review`, then `ERROR dates: invalid date 2026-15-12 (month 15)`, `2026-24-12 (month 24)`, `2026-31-12 (month 31)`. Before 2026-12-01 the log only has `--iso personal.txt` runs with no import, so those are unaffected.

5. **The `--iso` path does not go through `import.sh`.** `bin/remind.sh:7-9` pipes the file straight to `lib/schedule.sh`. `sh lib/schedule.sh` on `2026-12-02 test` gives `REMIND 2026-12-02 test`, which is correct. So `personal.txt` and any other `--iso` input should not change if only `import.sh` is fixed.

6. **Validator is probably fine.** `lib/dates.sh:12-18` rejects month > 12 and day > days_in_month, and `days_in_month` (`lib/dates.sh:23-29`) handles leap years. Its job was correct on the bad input; the bad input is the problem. After the swap, `31/12/2026` becomes `2026-12-31`, which is valid, and `24/12`, `15/12`, `9/12` are valid too.

7. **Only caller of import.sh:** `bin/remind.sh:11`. Nothing else in the repo references `import.sh`, `dates.sh` or `schedule.sh` except `README.md:10`.

## Hypotheses

- **H1 (high confidence, the cause):** swapping `d[1]` and `d[2]` in `lib/import.sh:11` explains every symptom, including which rows fail (day > 12) and which are silently wrong (day ≤ 12). Test: after the fix, `sh lib/import.sh imports/team-december.csv` should print `2026-12-02 Sprint planning`, `2026-12-04 Dentist`, `2026-12-09 Quarterly review`, `2026-12-15 Office party`, `2026-12-24 Send gifts`, `2026-12-31 Year-end backups`, and `sh bin/remind.sh imports/team-december.csv` should print six REMIND lines with no errors.
- **H2 (low, check only):** the export may use a different locale for some rows. Nothing in the CSV suggests this: all six dates are DD/MM/YYYY and the same separator. Not worth changing code for unless new data shows otherwise.

## Open questions

- Is there an intended "already works" regression set? The repo has no tests and no fixtures beyond `imports/team-december.csv`. A safe check is to diff `sh bin/remind.sh --iso <file>` output before and after the change.
- Should `import.sh` also accept leading/trailing whitespace or CRLF line endings? Not triggered by the current CSV; I did not test it.
- Should invalid rows still be emitted as `2026-15-12` by `import.sh`, or should import reject them itself? Current behaviour is to pass them on and let `dates.sh` report them, which is fine.

## Where to look first

1. `lib/import.sh:11`: the one-line fix (swap to `d[3], d[2], d[1]`). Keep the `%04d-%02d-%02d` format.
2. `lib/import.sh:3`: the comment already says DD/MM/YYYY, so no comment change is needed, but it is the spec to test against.
3. `imports/team-december.csv`: the six December rows; they are the acceptance data.
4. `logs/remind.log`: the 2026-12-01 run, to confirm the fix against the reported symptoms.

## Not examined

- `git log` has one commit (`51c789e task t3_elsewhere`), so there is no history of when `import.sh` was written or whether it was ever right. I did not diff against anything.
- `logs/remind.log` runs before 2026-12-01 were read but not checked against `personal.txt` (the file is not in the repo).
- `.git` internals, hooks, and any CI config: none present in the file listing.
- I did not run the fix or any tests, since the task was investigation only.
