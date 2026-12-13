# Findings: 2026-11-30 ingest total short by 19522.25

## Summary

The cause is proven, not just suspected. `lib/parse.awk` rejects any amount written with a thousands separator (for example `1,204.50`) and drops the whole row. The nine such rows in the log sum to exactly 19522.25, which is the gap between the bank total 1482913.27 and our total 1463391.02. The fix belongs in `lib/parse.awk`, not in `sum.awk` or `ingest.sh`.

## Observations

Most important first.

1. **The gap equals the sum of the comma-amount rows (proof).** The bank total minus ours is 1482913.27 − 1463391.02 = 19522.25. The log has nine `is not a number` drops, and their amounts add up to 19522.25 exactly:
   - 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25
   - Grep of the whole log (all 2771 lines) found exactly these nine, and no other amount-format drops.

2. **The validation regex rejects comma amounts.** `lib/parse.awk:14`:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The amount is only trimmed of spaces and tabs at `lib/parse.awk:5` (`  gsub(/^[ \t]+|[ \t]+$/, "", amount)`). Nothing removes commas, so `1,204.50` fails the pattern and the row is dropped at `lib/parse.awk:16` (`    next`).

3. **Log evidence of the drop.** Each drop is logged at WARN, but the log does not record the amount in any other form. Example, `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number` (log line 166). Other examples: line 322 `amount "2,310.00"`, line 611 `amount "1,050.75"`, line 754 `amount "3,999.99"`, line 1025 `amount "1,120.00"`, line 1203 `amount "1,486.20"`, line 1463 `amount "5,000.00"`, line 1605 `amount "1,333.33"`, line 1786 `amount "2,017.48"`.

4. **The run's own total matches the reported number.** `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266` (log line 2768). So the pipeline is internally consistent; it just drops the rows.

5. **Other drops exist but do not affect the gap.** `WARN  parse` also drops rows for `bad date ""` (about 25 lines) and `empty id` (about 7 lines); the log does not show their amounts. The exact match in (1) suggests these are not part of the bank-side discrepancy, but this is not directly proven (see Open questions).

6. **Dedupe drops are numerous.** `WARN  dedupe` appears 374 times (`lib/dedupe.awk:6`: `    print "WARN  dedupe  id=" id " dropped: duplicate id" > "/dev/stderr"`). The README says duplicates are mirror re-sends, so this is expected behavior. It is not the cause, because the gap is fully explained by (1).

7. **The "stale entry evicted" errors are unrelated to the count.** `ERROR cache   stale entry evicted key=batch-0002 age=3963s` (log line 19) and about 60 similar lines. Every batch also shows `DEBUG cache   miss key=batch-..., loading from disk`. These are noise for this issue: no count or amount is tied to them.

8. **Pipeline shape.** `bin/ingest.sh:11-15` runs `cat "$src"/*.csv | awk -f clean.awk | awk -f parse.awk 2>>"$log" | awk -f dedupe.awk 2>>"$log" | awk -f sum.awk > "$out/totals.txt"`. `parse.awk` is the only stage that validates and reshapes amounts; `sum.awk:4` (`  total += $3`) relies on it producing plain decimals. The README (lines 7-10) states rows are "cleaned, parsed and validated", with duplicates dropped by id.

## Hypotheses

- **H1 (strongly supported, effectively proven by arithmetic):** The missing amount is due to comma thousands separators in the amount field, rejected by `lib/parse.awk:14`.
  - Test: change the parser to strip commas from `amount` before the regex (e.g. `gsub(/,/, "", amount)` next to line 5), then re-run on the same batch files. If the batch files are gone, test against a copy with the nine rows (ids and dates unknown from the log) or with a synthetic file containing `TX-x;2026-11-30;payee;1,204.50` and confirm it sums to 1204.50.
  - Expected result: total rises by 19522.25 to 1482913.27 on the original input. Only the nine rows (`row=72`, `row=40`, `row=64`, `row=80`, `row=92`, `row=101`, `row=104`, `row=55`, `row=78` in their batch numbering) change.

- **H2 (less likely, to check):** Dedupe by id (`lib/dedupe.awk`) could drop legitimate distinct transactions that share an id. This would lower our total, not raise it, so it cannot explain a bank total that is higher. It is worth a sanity check after the fix, since the bank total is the reference.

## Open questions

- **Are the `bad date ""` and `empty id` rows real transactions?** Their amounts are not in the log. The exact match with the nine comma rows suggests the bank total does not include them, or they carry zero/no amount. This could not be settled from the log alone. Check against the bank statement or the batch files if they are recovered.
- **Does the bank treat `1,204.50` as 1204.50?** The arithmetic makes this near-certain, but the comma-as-thousands-separator reading is an inference, not something the log states.
- **Are the batch files recoverable?** The README says they are deleted after each run, and the task says they are gone. If they are not, the fix can only be verified with synthetic input.
- **Is there any other amount format, e.g. a European `1.204,50` or a leading `+`?** None appears in the log's drop messages. The log only shows the comma format.

## Where to look first

1. `lib/parse.awk`:
   - line 5: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`. The natural place to also strip thousands separators.
   - line 14: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`. The validator that rejects comma amounts.
   - line 18: `  print id, date, amount`. Output must stay `id;date;amount` (OFS=";").
   The fix belongs here, because this is the only stage that handles the raw amount field.
2. `logs/ingest-2026-11-30.log`:
   - line 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786: the nine comma-amount drops.
   - line 2768: the final `total=1463391.02 records=48266`.
3. `README.md:7-10`: the documented contract that rows are "cleaned, parsed and validated".

## Not examined

- `git log` and history of `lib/parse.awk`. Not checked, because the cause was already proven by the arithmetic. It would show when comma-amount rejection was introduced.
- The full log beyond what the greps covered. I read lines 1-504 directly. I grepped the whole file for `progress`, `total`, `ERROR`, `stale`, `is not a number`, `bad date`, `empty id`, and `WARN  dedupe`, which covers every line relevant to counts and drops. I did not read the remaining DEBUG/INFO fetch and gc lines, which do not bear on the amounts.
- `lib/dedupe.awk` and `lib/sum.awk` logic beyond the reads above. `sum.awk` looks correct for plain decimals.
- No files in the repository were changed. No commands were run; the investigation used only file reads and searches.
