# Findings: 2026-11-30 ingest shortfall

**Summary:** Proven cause. `lib/parse.awk` throws away amounts that use a thousands separator (e.g. `1,204.50`). The log shows 9 such rows dropped. Their amounts add up to exactly **19522.25**, and 1482913.27 − 1463391.02 = 19522.25. The fix belongs in `lib/parse.awk`: strip `,` thousands separators before the numeric check.

## Observations
1. `lib/parse.awk:5` `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`: only whitespace is trimmed. Commas stay in the amount.
2. `lib/parse.awk:14` `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`: this test rejects `1,204.50`, and the row is dropped with a WARN, which nobody acts on.
3. The 9 drops in the log, all `WARN  parse ... dropped: amount "X" is not a number`:
   - `logs/ingest-2026-11-30.log:166` `... row=72 dropped: amount "1,204.50" is not a number`
   - `:322` "2,310.00"; `:611` "1,050.75"; `:754` "3,999.99"; `:1025` "1,120.00"; `:1203` "1,486.20"; `:1463` "5,000.00"; `:1605` "1,333.33"; `:1786` "2,017.48"
   - Their sum with the commas removed is 19522.25 (computed with awk), which matches the gap to the cent.
4. `logs/ingest-2026-11-30.log:2768` `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`: this is the reported total.
5. Other WARN/ERROR lines, for completeness: 374 `dedupe ... duplicate id`, 29 `parse ... bad date ""`, 7 `parse ... empty id`, plus mirror timeouts, upload HTTP retries and cache evictions. The gap is fully explained without them, so they look like legitimate drops or noise.

## Hypotheses
- None left open for the total. Suggested fix in parse.awk, after the trim: `if (amount ~ /^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$/) gsub(/,/, "", amount)`. This accepts only well-formed grouping. A plain `gsub(/,/,"",amount)` is simpler but would also accept malformed values. `{n}` intervals may not work in every awk; if not, spell the pattern out as `[0-9][0-9][0-9]`. To test: a small batch dir with a `1,204.50` row, then run `sh bin/ingest.sh <dir> <out>`.

## Open questions
- Could amounts come in a European format (`1.204,50`)? None appear in the log.
- Were any dropped rows also duplicates? Parse runs before dedupe, so the dropped rows never reached dedupe. The exact match suggests none were.

## Where to look first
- `lib/parse.awk` (amount validation, lines 5 and 14).
- `bin/ingest.sh`, which shows the pipeline order: clean → parse → dedupe → sum.

## Not examined
- No batch files exist, so I did not run a reproduction. I did not check the semantics of `clean.awk`, `dedupe.awk` and `sum.awk` beyond a quick read; they look fine.
