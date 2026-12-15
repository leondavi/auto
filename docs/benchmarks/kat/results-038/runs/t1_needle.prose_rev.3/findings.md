# Findings

**Summary:** The shortfall is caused by `lib/parse.awk` rejecting amounts with thousands separators (e.g. `1,204.50`) as "not a number". The 9 such rows logged on 2026-11-30 sum to exactly 19522.25, which is the whole gap (1482913.27 − 1463391.02). Cause is proven by arithmetic against the log. The batch files are gone, so I could not run the pipeline on the real data.

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This regex accepts no commas. Amounts like `1,204.50` fail, and line 15 logs and drops the row: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
2. `logs/ingest-2026-11-30.log` has 9 such WARNs, at lines 166, 322, 611, 754, 1025, 1203, 1463, 1605 and 1786. For example, line 166: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   The other values are 2,310.00, 1,050.75, 3,999.99, 1,120.00, 1,486.20, 5,000.00, 1,333.33 and 2,017.48. With commas removed they sum to **19522.25**, which equals the reported gap exactly. I checked this with awk.
3. The dropped rows are silent in the output. `lib/sum.awk:8` — `  printf "total %.2f\n", total` only sees rows that survive parse. `bin/ingest.sh:13` — `  | awk -f "$here/lib/parse.awk" 2>>"$log" \` sends the warnings to the log only. Nothing fails or flags the run.
4. Other WARN/ERROR classes in the log, which do not explain the gap:
   - 29 `bad date ""` drops (e.g. log line 15: `2026-11-30T02:00:29Z WARN  parse   row=107 dropped: bad date ""`). They are not counted in the 19522.25, which the comma rows already explain in full. Their amounts are not in the log, so I can't rule out a smaller offsetting effect. I did not investigate them.
   - 7 `empty id` drops (e.g. log line 216).
   - 374 dedupe drops: 370 ids dropped once and 2 ids dropped twice. This is consistent with the mirror re-sends the README describes (`README.md:10`: "Transaction ids are unique across all batches.").
   - 49 mirror timeouts, 46 upload 503s and 43 cache evictions. These look like noise.

## Hypotheses
- Fix location: `lib/parse.awk`. Allow, or strip, thousands separators before validating the amount. A minimal change is `gsub(/,/, "", amount)` after the trim at line 5. A stricter alternative is to accept `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` and then strip the commas.
- The stripped value has to be what gets printed at line 18 (`print id, date, amount`). `sum.awk` uses `$3` as a number, and awk would read `1,204.50` as 1.
- To test: build a small batch dir with `id;date;payee;amount` rows, including `1,204.50` and `-2,310.00`. Run `sh bin/ingest.sh <dir> <outdir>` and check that `totals.txt` includes them.
- Caveat: with `FS=";"`, a locale that uses `,` as the decimal mark (e.g. `1.204,50`) would be a different format. The log shows only the `1,204.50` style.

## Open questions
- Whether the 29 `bad date ""` and 7 `empty id` rows carry real money. The log has no amounts for them and the batch files are deleted. The exact match of 19522.25 suggests they are either legitimately empty or their effect is zero. Worth asking the bank or upstream.
- Whether any bank amounts use a different format, such as a currency symbol or `1.204,50`. The log shows none.
- Whether a negative amount like `-1,000.00` ever occurs. The log shows none.

## Where to look first
- `lib/parse.awk:14` (and `:5`, where the amount is trimmed). This is the fix location.
- `lib/clean.awk` and `lib/dedupe.awk` are fine as far as the log shows.
- `bin/ingest.sh:13` — consider making the run report or fail loudly on dropped rows, since the data loss was invisible in `totals.txt`.

## Not examined
- I did not run the pipeline. There is no batch data and I was told not to change the repo.
- I did not read the log's INFO/DEBUG lines in detail (fetch, cache, gc). They are noise and do not relate to the totals.
- I did not check the per-batch `accepted=`/`dropped=` counts against the WARN counts.
