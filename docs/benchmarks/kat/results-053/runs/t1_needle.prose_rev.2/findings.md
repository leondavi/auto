# Findings

- **Summary:** Cause found and checked against the numbers. `lib/parse.awk` drops rows whose amount has a thousands separator (e.g. `1,204.50`). The 9 such rows in the log add up to exactly the shortfall, 19522.25. The fix belongs in `lib/parse.awk`.

## Observations

1. `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The regex does not allow `,` in the amount. A row like `1,204.50` fails it and is dropped at lines 15-16:
   - `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
   - `    next`
   Nothing downstream is affected apart from the missing row. `lib/sum.awk:4` (`total += $3`) never sees it.

2. The log has 9 lines of the form `WARN  parse   row=N dropped: amount "X,XXX.XX" is not a number`. Examples:
   - `logs/ingest-2026-11-30.log:166`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322`: `2026-11-30T02:08:42Z WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - Also at lines 611 (`1,050.75`), 754 (`3,999.99`), 1025 (`1,120.00`), 1203 (`1,486.20`), 1463 (`5,000.00`), 1605 (`1,333.33`) and 1786 (`2,017.48`).
   - Checked with awk: the 9 amounts, commas removed, sum to **19522.25**.
   - Reported gap: 1482913.27 - 1463391.02 = **19522.25**. These match exactly, so this explains the whole gap.
   - Every such amount uses `.` as the decimal point and `,` as the thousands separator.

3. Other drops in the log are not part of the gap:
   - `WARN  parse ... bad date ""` and `empty id` drops, many of them. Examples: `logs/ingest-2026-11-30.log:15` (`row=107 dropped: bad date ""`) and `:216` (`row=69 dropped: empty id`). Their amounts are not in the log, so I could not check them. The totals gap is fully explained without them, so they are probably real bad rows.
   - 374 `WARN  dedupe ... duplicate id` lines (for example `:16`). README line 10 says "Transaction ids are unique across all batches", and `lib/dedupe.awk:5` is `if (seen[id]++) {`. These look correct, and the dedupe lines do not log an amount.

4. `ERROR cache stale entry evicted key=batch-NNNN age=...s` appears often (for example `logs/ingest-2026-11-30.log:19`). It does not exist in the shell or awk code, so it looks like noise from a different component. It is not tied to any dropped rows.

5. `bin/ingest.sh:11-15` is the pipeline: `cat "$src"/*.csv | awk -f clean.awk | awk -f parse.awk 2>>"$log" | awk -f dedupe.awk 2>>"$log" | awk -f sum.awk > "$out/totals.txt"`. Field separator is `;`, so a comma inside the amount is part of the field. `lib/clean.awk` only strips `\r`, the header line and blank lines.

## Hypotheses

- Proven in numbers (observation 2): the bank started sending amounts with thousands separators. The parser treats them as invalid and drops the row, so the total is low.
- Fix, to apply in `lib/parse.awk`:
  - Strip the thousands commas from `amount` before the numeric check, for example `gsub(/,/, "", amount)` after the trim at line 5.
  - Be stricter if you prefer: accept `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` as well as the plain form, then strip the commas. This avoids accepting junk such as `1,2,3`.
  - The value printed at line 18 must be the stripped one, or `sum.awk` will add `1` instead of `1204.50`.
- How to test: write a small CSV with `;` separators and a header. Include `T1;2026-11-30;x;1,204.50`, a plain amount, a negative amount and `-1,000.00`. Run `sh bin/ingest.sh <dir> <outdir>` and check that the total includes the comma rows. The README allows `sh bin/*` and `sh lib/*` commands, and `repro.sh` is not in the repo.

## Open questions

- Is it always `,` for thousands with `.` for decimals? In the log all 9 are in that form. A European format such as `1.204,50` would need separate handling. None appear in the log, but a dropped one would show up as `is not a number` in the same way.
- Can a thousands-separated amount also be negative, or have a currency symbol or spaces? The log shows none.
- Whether the bad date and empty id rows are legitimate rejects. Their amounts are not logged, so this cannot be determined from the log. Maybe also log the raw row or the amount in those warnings.
- The batch files are gone, so the corrected total for 2026-11-30 cannot be recomputed by rerunning. Expected corrected total is 1463391.02 + 19522.25 = 1482913.27, assuming there are no other discrepancies.

## Where to look first

- `lib/parse.awk:14` (amount check) and `:18` (printed value). This is the only change needed.
- `logs/ingest-2026-11-30.log`: search for `dropped: amount` to see the affected rows.

## Not examined

- The other log lines (INFO/DEBUG fetch, cache, gc). They look like routine noise from a component that is not in this repo.
- The bad date / empty id drops: not needed to explain the gap, and the data is not available.
- I did not run the pipeline (no batch data) and did not modify any file other than this one.
- `.git` history: only one commit.
