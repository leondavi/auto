# Findings

- **Summary:** The shortfall is fully explained. `lib/parse.awk` drops rows whose amount has a thousands separator (e.g. `1,204.50`) as "not a number". Nine such rows in the 2026-11-30 log add up to 19522.25, which is exactly 1482913.27 - 1463391.02.

## Observations

1. `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The regex accepts only plain digits with an optional decimal part. It rejects `1,204.50`.
   `lib/parse.awk:15` is `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`, followed by `next`. The row is dropped and never reaches `sum.awk`.
2. The log has 9 lines of the form `WARN  parse   row=N dropped: amount "X,XXX.XX" is not a number`. I extracted them with an awk script, stripped the commas and summed them. The sum is 19522.25 (awk printed 19522.2 at default precision, so the cents were rounded in the print).
   Examples in `logs/ingest-2026-11-30.log`:
   - line 166: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - line 322: `2026-11-30T02:08:42Z WARN  parse   row=40 dropped: amount "2,310.00" is not a number`
   - line 611: `2026-11-30T02:15:51Z WARN  parse   row=64 dropped: amount "1,050.75" is not a number`
   - line 754: `2026-11-30T02:19:17Z WARN  parse   row=80 dropped: amount "3,999.99" is not a number`
   - line 1025: `2026-11-30T02:26:30Z WARN  parse   row=92 dropped: amount "1,120.00" is not a number`
   - line 1203: `2026-11-30T02:31:12Z WARN  parse   row=101 dropped: amount "1,486.20" is not a number`
   - line 1463: `2026-11-30T02:37:45Z WARN  parse   row=104 dropped: amount "5,000.00" is not a number`
   - line 1605: `2026-11-30T02:41:30Z WARN  parse   row=55 dropped: amount "1,333.33" is not a number`
   - line 1786: `2026-11-30T02:46:45Z WARN  parse   row=78 dropped: amount "2,017.48" is not a number`
3. The log has 45 `WARN  parse` lines in total. The other 36 are `bad date ""` and `empty id` drops, which are not part of the gap (see Open questions). The log also has about 679 `dropped` lines overall, mostly `WARN  dedupe ... dropped: duplicate id`, `INFO parse ... dropped=N` summaries and DEBUG noise.
4. `lib/sum.awk:4`: `  total += $3`. The sum itself is plain. `lib/sum.awk:8` is `  printf "total %.2f\n", total`. No other stage changes amounts.
5. `lib/clean.awk` only strips CR, the header and blank lines. `lib/dedupe.awk:5` is `  if (seen[id]++) {`. It dedupes by id only, which matches the README ("Transaction ids are unique across all batches").
6. `bin/ingest.sh:13`: `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`. Parse warnings go to the log, and the run still exits successfully with a smaller total. Nothing flags that rows were lost.

## Hypotheses

- Proven by arithmetic: the cause is the amount regex at `lib/parse.awk:14`. The bank sends some amounts with a comma as the thousands separator (the batch files have no other documented format).
- Test: run `sh bin/ingest.sh` on a small temp batch dir (outside the repo, or with an out-dir argument) containing `id;date;payee;amount` rows. Include one row with amount `1,204.50`. Before the fix it is dropped. After the fix the total should include 1204.50.

## Fix location

- Fix in `lib/parse.awk`, around lines 5 and 14. Strip thousands commas from `amount` before validating, for example `gsub(/,/, "", amount)` after the trim at line 5. Then `print id, date, amount` at line 18 emits a clean number for `sum.awk`.
- Be careful that a locale that uses a comma as the decimal separator (`1.204,50`) would be different. The log only shows `,ddd.dd` forms.
- Consider making the "not a number" drops louder (a count, or a non-zero exit) so silent loss is noticed.

## Open questions

- The 36 `bad date ""` / `empty id` drops (for example `logs/ingest-2026-11-30.log:15` and `:216`) are not needed to explain the gap. The nine amount rows account for it exactly. I did not check whether those rows are genuinely garbage, or whether they are shifted or malformed rows that also hold real money. If the bank total is matched exactly without them, they are probably junk. That fits the exact match.
- I could not confirm that the bank statement includes exactly these nine rows, because the batch files are gone. The arithmetic match is strong evidence.
- Whether any amounts in the dropped rows use a different format (negative with comma, `-1,000.00`) is unknown. The regex handles a leading `-`, so stripping commas first would also cover it.

## Where to look first

1. `lib/parse.awk:14`, the validation regex. This is the bug.
2. `logs/ingest-2026-11-30.log`: search for `not a number` to see the nine rows.
3. `bin/ingest.sh:11-15`, the pipeline, only to see the stage order.

## Not examined

- `.git` history. There is one commit ("task t1_needle"), so there is nothing to diff.
- The DEBUG, fetch, cache, gc and upload lines in the log, including `ERROR upload archive returned HTTP 503`. They look like noise and are unrelated to totals. I did not read them closely.
- Per-batch `INFO parse batch=... accepted=... dropped=...` summaries. I did not reconcile them against the WARN lines.
- Nothing was run against sample data. I did not execute the pipeline, because no batch data exists.
