# Findings

- **Summary:** The shortfall is fully explained by 9 rows whose amount has a thousands separator (e.g. `1,204.50`). `lib/parse.awk` rejects them as "not a number" and drops them. The nine amounts sum to exactly 19522.25, which equals the gap (1482913.27 - 1463391.02). The fix belongs in `lib/parse.awk`.

## Observations

1. `lib/parse.awk:14` — the amount check rejects any comma:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   `lib/parse.awk:15` logs the drop and `lib/parse.awk:16` skips the row:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
2. The log shows 9 such drops. Each is a WARN from `parse`, and each is a real amount with a comma thousands separator:
   - `logs/ingest-2026-11-30.log:166` `row=72 dropped: amount "1,204.50" is not a number`
   - `logs/ingest-2026-11-30.log:322` `"2,310.00"`
   - `logs/ingest-2026-11-30.log:611` `"1,050.75"`
   - `logs/ingest-2026-11-30.log:754` `"3,999.99"`
   - `logs/ingest-2026-11-30.log:1025` `"1,120.00"`
   - `logs/ingest-2026-11-30.log:1203` `"1,486.20"`
   - `logs/ingest-2026-11-30.log:1463` `"5,000.00"`
   - `logs/ingest-2026-11-30.log:1605` `"1,333.33"`
   - `logs/ingest-2026-11-30.log:1786` `"2,017.48"`
3. Arithmetic check: 1204.50 + 2310.00 + 1050.75 + 3999.99 + 1120.00 + 1486.20 + 5000.00 + 1333.33 + 2017.48 = 19522.25. The reported gap is 1482913.27 - 1463391.02 = 19522.25. This is an exact match, so there is no unexplained remainder.
4. `logs/ingest-2026-11-30.log:2768` `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`. This matches the reported `out/totals.txt` value.
   `logs/ingest-2026-11-30.log:2770` `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`.
   The run exited 0, so the drops did not fail it.
5. The silent failure is by design. `bin/ingest.sh:13` is `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`. Drops are only WARN lines on stderr, and the run still reports success.
6. Other parse drops are in the log: about 36 `bad date ""` rows and 5 `empty id` rows (e.g. `logs/ingest-2026-11-30.log:15`, `:216`). They do not appear to contribute to the gap, since the 9 comma rows explain it exactly. I could not see their amounts, because the batch files are gone.
7. The other stages look fine. `lib/clean.awk`, `lib/dedupe.awk` (drops repeated ids, logged as `dedupe ... duplicate id`) and `lib/sum.awk` (`total += $3`) have no defect I could see for this symptom. The README says ids are unique across batches (`README.md:10`) and the bank mirror re-sends rows, so the dedupe drops are expected.
8. `lib/parse.awk:7` reports `row=" NR "`, which is the row number in the cleaned stream across all concatenated files (clean.awk removes the headers and blank lines). The log's `row=` values (e.g. 72, 40) are therefore not per-file line numbers and cannot be used to locate the rows in the original files.

## Hypotheses

- **Cause (high confidence):** the bank started emitting amounts with a comma thousands separator, which parse.awk's strict numeric regex rejects. The exact-sum match is strong evidence.
- **Fix:** in `lib/parse.awk`, strip commas from `amount` before validating, e.g. `gsub(/,/, "", amount)`. Put it next to the existing trim at line 5, then keep the regex check. Then `print id, date, amount` emits the clean number.
  - This assumes a comma is always a thousands separator (`1,204.50`). Check that none of the data uses a decimal comma (`12,50`). All 9 logged examples have the form `N,NNN.NN`, so a stricter option is to accept only `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` and strip the commas.
- **Test:** `sh repro.sh*` is allowed, but no `repro.sh` exists in the repo. Create a small CSV in a temp dir with header `id;date;payee;amount` and rows such as `TX-1;2026-11-30;Acme;1,204.50` and `TX-2;2026-11-30;Acme;10.00`. Run `sh bin/ingest.sh <dir> <outdir>`. Before the fix the total is 10.00. After the fix it should be 1214.50.

## Open questions

- Whether the `bad date ""` and `empty id` rows are genuinely malformed or hide real money. The batch files are deleted, so the log cannot say. The exact match on the gap suggests they are not needed for this reconciliation, but the bank statement may not itself include them.
- Why dates are empty so often (about 36 rows). It might be an upstream formatting issue, or it might be the semicolon-delimited parse hitting quoted fields. This is outside the reported gap.
- Whether a quoted payee containing `;` could shift fields. I saw no evidence of it.

## Where to look first

1. `lib/parse.awk:5` and `:14` — add comma stripping and validation here.
2. `bin/ingest.sh:13` — optional hardening: make parse drops visible or fatal in the exit status or `totals.txt`. Currently exit=0 hides lost money.
3. `README.md` — document the accepted amount format.

## Not examined

- Log lines 505–2767 were read only through grep for `parse` WARNs, plus the tail lines. I did not read the per-batch fetch, cache, gc, mirror and upload noise (HTTP 503 retries, stale cache evictions), which looks unrelated to the totals.
- The cache and upload ERRORs are not in the code (no such code exists in this repo). They did not affect the sum, since `sum` reported records=48266.
- I did not run any code, because no sample data exists and no repro script is present.
