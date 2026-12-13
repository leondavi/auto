# Findings

- **Summary:** The shortfall is explained exactly. `lib/parse.awk` drops any row whose amount has a thousands separator (e.g. `1,204.50`). Nine such rows were dropped on 2026-11-30, and they sum to 19522.25, which is the gap between the bank total and ours.

## Observations

1. The gap is 1482913.27 - 1463391.02 = **19522.25**.
2. The log's final totals line is `logs/ingest-2026-11-30.log:2768`: `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`. It matches the reported `out/totals.txt`.
3. The amount check in `lib/parse.awk:14` rejects any comma:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   It then logs the drop at `lib/parse.awk:15`:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
   The amount is only trimmed at `lib/parse.awk:5` (`gsub(/^[ \t]+|[ \t]+$/, "", amount)`). Commas are never removed.
4. Nine log lines show `dropped: amount "X,XXX.XX" is not a number`. Their amounts are:

   | Log line | Amount |
   |---|---|
   | 166 | 1,204.50 |
   | 322 | 2,310.00 |
   | 611 | 1,050.75 |
   | 754 | 3,999.99 |
   | 1025 | 1,120.00 |
   | 1203 | 1,486.20 |
   | 1463 | 5,000.00 |
   | 1605 | 1,333.33 |
   | 1786 | 2,017.48 |

   Their sum is **19522.25**, an exact match for the gap. For example, line 166 reads: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`.
5. `lib/sum.awk:4` (`total += $3`) would also misread a comma amount. awk would read `1,204.50` as `1`. So comma amounts must be normalised before the sum, not only accepted by the validator.
6. The CSV field separator is `;` (`lib/parse.awk:2`: `BEGIN { FS = ";"; OFS = ";" }`). Because of that, a comma inside the amount is a thousands separator and not a field break.
7. The `bad date ""` and `empty id` drops (about 35 and 6 rows) are a separate matter. Examples are log lines 15, 146 and 216. I did not look into them. Whether they also hide money is unknown (see open questions).
8. The `dedupe` warnings (`lib/dedupe.awk:6`) look like normal mirror re-sends. The README says ids are unique across batches. They do not explain the gap, because the comma rows alone account for all of it.
9. Other log noise looks unrelated: `ERROR cache stale entry evicted`, `ERROR upload archive returned HTTP 503`, and `WARN mirror timeout`.

## Hypotheses

- **Cause (very likely, supported by the exact arithmetic):** the bank started emitting amounts with thousands separators. `parse.awk` treats them as invalid and drops the rows silently, apart from a WARN on stderr.
- **Fix:** in `lib/parse.awk`, after line 5, strip commas from the amount, for example `gsub(/,/, "", amount)`, before the regex check at line 14. Keep `print id, date, amount` (line 18) emitting the cleaned value so `sum.awk` adds the right number.
  - Consider validating the thousands grouping strictly, for example `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$`. This avoids accepting junk like `1,2`.
  - Decide whether a bare `1,5` should be rejected. It could be a decimal comma.
- **Test:** run `sh repro.sh` if it exists (it does not in this repo). Otherwise pipe a few rows through `awk -f lib/parse.awk`. For example, `printf 'TX-1;2026-11-30;x;1,204.50\n' | awk -f lib/parse.awk` should print `TX-1;2026-11-30;1204.50`. Then run `sh bin/ingest.sh <tmpdir>` on a small batch and check that the total includes the comma row. The original batch files are gone, so the 19522.25 figure can only be checked from the log.

## Open questions

- Do the `bad date ""` and `empty id` rows carry money? The logs do not show their amounts. The arithmetic already closes the gap without them, so they are probably genuinely malformed. They could still deserve a look, for instance if the date field is empty because of a shifted column.
- Should dropped rows make the run fail or show up loudly in `out/totals.txt`? Today they only go to the log, which is how this went unnoticed. This is a design choice for the next agent.
- Whether negative amounts with separators (`-1,000.00`) occur. I saw no log evidence either way.

## Where to look first

1. `lib/parse.awk:5` and `lib/parse.awk:14`. This is where the fix belongs.
2. `lib/sum.awk:4`. Only to confirm that it needs clean numeric input.
3. `bin/ingest.sh:13`. Parse warnings go to `$INGEST_LOG` (or stderr). The log only keeps drop counts, not amounts.

## Not examined

- Log lines 505-2767 were not read in full. I only grepped them for `WARN  parse` and for the final totals. The routine fetch, cache, gc, mirror and upload lines add nothing to the cause.
- I did not run any scripts. No batch data exists, so the check was by arithmetic on the log only.
- `.git` history was not looked at beyond the single commit.
