# Findings

**Summary:** The shortfall of 19522.25 (1482913.27 − 1463391.02) is exactly the sum of nine rows that `lib/parse.awk` dropped because their amounts contain a thousands separator ("1,204.50" etc.). The fix belongs in the amount handling, either in `lib/clean.awk` or `lib/parse.awk`. I did not change any code.

## Observations

1. `lib/parse.awk:14` rejects any amount with a comma:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   and `lib/parse.awk:15` logs and drops the row:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
   Dropped rows are not added to the total, so they are silently lost.

2. The log has exactly nine such WARNs (`logs/ingest-2026-11-30.log`, lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786). Amounts:
   1,204.50 / 2,310.00 / 1,050.75 / 3,999.99 / 1,120.00 / 1,486.20 / 5,000.00 / 1,333.33 / 2,017.48.
   Their sum is 19522.25, which equals the discrepancy to the cent. The comma amounts are therefore the whole gap.
   Example, line 166: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   All nine are >= 1000 and use US-style formatting (comma = thousands, dot = decimals).

3. The log's final lines: `logs/ingest-2026-11-30.log` tail has
   `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
   `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`
   The run exited 0 with no sign of trouble, so the loss was silent.

4. Row accounting is consistent: 48685 read − 374 duplicate-id drops − 29 `bad date ""` − 7 `empty id` − 9 comma amounts = 48266 records. So the nine comma rows are the only missing money. Counts came from grepping the log.

5. `bin/ingest.sh:23-27` is the pipeline: `cat "$src"/*.csv | clean.awk | parse.awk | dedupe.awk | sum.awk`. `lib/clean.awk` strips CR, header lines and blank lines only, and does not touch amounts. `lib/sum.awk:5` does `total += $3`. A value like "1,204.50" would be numerically truncated to 1 by awk, so the comma must be removed before summing, not just before validation.

6. Other drops that are not part of the gap (the amount alone accounts for it):
   - 29 rows with `bad date ""` and 7 with `empty id`. These rows may or may not carry money, and the batch files are gone, so I cannot tell.
   - The first occurrence of each duplicate id is kept (`lib/dedupe.awk:5-6`, `if (seen[id]++)`), which is correct per README ("ids unique across all batches").

## Hypotheses

- Cause (strongly supported, arithmetic matches exactly): the bank started emitting amounts with thousands separators in some rows, and the parser's strict regex rejects them. Test: pipe a small sample through the pipeline, e.g. `printf 'TX-1;2026-11-30;x;1,204.50\n' | awk -f lib/clean.awk | awk -f lib/parse.awk`. Currently it drops the row with the WARN above. After the fix it should output `TX-1;2026-11-30;1204.50`.
- Suggested fix: strip thousands separators from the amount before validation, e.g. in `lib/parse.awk` after the trim at line 5, `gsub(/,/, "", amount)`. It is safer to only accept commas in the proper grouping pattern (`^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`) and reject other comma values, because a European-style "1,50" (decimal comma) would otherwise become 150. All nine seen amounts are US-style.
- Secondary suggestion: make parse drops visible in the exit status or the totals output, since the job reported exit=0 despite 9 numeric rows dropped.

## Open questions

- Whether any of the 29 `bad date ""` and 7 `empty id` rows carry money. The bank total matches without them, which suggests they are blank or garbage lines, but this is not provable without the batch files.
- Why the bank format changed (whether comma amounts are quoted/new, or whether the fields could contain `;`).
- Whether earlier nights had the same problem, since only the 2026-11-30 log is available.

## Where to look first

- `lib/parse.awk:4-5, 14` — amount extraction and validation; the fix goes here (or in `lib/clean.awk` if you prefer to normalise earlier).
- `lib/sum.awk` — no change needed if parse emits clean numbers.
- `logs/ingest-2026-11-30.log` — grep `is not a number` for the evidence.

## Not examined

- Batch files: deleted, so I could not reproduce with the real data.
- The noise in the log (503 upload retries, mirror timeouts, cache evictions, GC lines): unrelated to the total and not investigated.
- No repro script exists (`repro.sh` is not in the repo); I did not run the pipeline, and no files other than this one were created.
