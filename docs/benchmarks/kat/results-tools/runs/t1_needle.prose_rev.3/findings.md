# Findings

- **Summary:** The ingest drops every row whose amount uses a thousands separator (e.g. `1,204.50`). `lib/parse.awk` rejects them as "not a number". The nine such rows in the log add up to exactly the reported shortfall of 19522.25.

## Observations

1. The amount validator only accepts plain digits with an optional decimal part. A comma makes the row fail, and the row is dropped with a WARN.
   - `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   - `lib/parse.awk:15`: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
   - Only leading and trailing whitespace is stripped (`lib/parse.awk:5`: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`). Commas are never removed.

2. The log has 9 rows dropped with the message `amount "<N,NNN.NN>" is not a number`. These are the log lines (`logs/ingest-2026-11-30.log`):
   - line 166: `WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - line 322: `... amount "2,310.00" ...`
   - line 611: `... amount "1,050.75" ...`
   - line 754: `... amount "3,999.99" ...`
   - line 1025: `... amount "1,120.00" ...`
   - line 1203: `... amount "1,486.20" ...`
   - line 1463: `... amount "5,000.00" ...`
   - line 1605: `... amount "1,333.33" ...`
   - line 1786: `... amount "2,017.48" ...`

   Sum: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = **19522.25**. The reported gap is 1482913.27 − 1463391.02 = **19522.25**. This matches to the cent.

3. The run's own total is at `logs/ingest-2026-11-30.log:2768`: `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`. It matches the user's `out/totals.txt` figure.

4. Nothing flagged this as an error. Dropped rows are only WARN lines on stderr. `bin/ingest.sh:13` does `| awk -f "$here/lib/parse.awk" 2>>"$log"`, and no step compares dropped counts or fails the run.

5. `lib/sum.awk:4` (`  total += $3`) does plain numeric addition. It is not at fault. A value like `1,204.50` would be read as `1` if it ever got through.

## Hypotheses

- **Cause (very likely):** The bank started sending some amounts with `,` thousands separators, or it always did. The parser treats them as invalid. The exact match in observation 2 makes this near-certain.
  - To test: run `printf 'TX-1;2026-11-30;x;1,204.50\n' | awk -f lib/parse.awk`. It should print the WARN and no output row.
- **Fix location:** `lib/parse.awk`, just before the check at line 14. Remove thousands commas from `amount`, for example `gsub(/,/, "", amount)`, so the existing regex then passes.
  - A stricter option is to accept only `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` and then strip the commas.
  - Do not change `sum.awk`.
  - Unconditional comma stripping would wrongly accept `1,5` as 15, so a strict pattern is safer.
- **Format ambiguity:** If the bank ever uses a European format (`1.204,50`), stripping commas would be wrong. The log only shows US style (comma thousands, dot decimal).

## Open questions

- The 9 comma rows explain the whole gap, but the log also has many `bad date ""` and `empty id` drops. Those may be genuinely malformed rows, or rows with a shifted column or a stray `;`, and they may hide lost money. The batch files are gone, so I could not check. They are not needed to explain the gap, since the gap is accounted for exactly.
- The log's `row=N` numbers look per-batch (for example `row=107` under batch 0002). In `bin/ingest.sh`, `parse.awk` reads one concatenated stream, so `NR` would be global. The log was probably produced by a different or older wrapper. I did not resolve this, and it does not affect the cause.
- I did not check whether quoted fields or amounts like `"1,204.50"` appear in the data. The `;` delimiter makes commas safe at the field level.

## Where to look first

1. `lib/parse.awk:5-14`: amount normalisation and validation. This is the fix location.
2. `bin/ingest.sh:11-15`: the pipeline. Consider surfacing the dropped-row count and amounts, so silent drops are visible.
3. `README.md:7-10`: documents the CSV format as `id;date;payee;amount`. It does not mention thousands separators, so update it if the format is clarified.

## Not examined

- Log lines 505-2767 were not read line by line. I grepped for `WARN  parse` and for summary/total/fatal lines only. Other ERROR lines are `cache`/`upload`/`mirror` noise, and I did not review them. They do not appear related to row loss.
- The dedupe WARNs. I assumed they are legitimate mirror re-sends, per the README. I could not verify this without the batch files.
- I did not run any code, and no sample data exists in the repo. There is no `out/` directory and no tests. Git history is a single commit.
