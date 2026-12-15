# Findings

- **Summary:** The shortfall (1482913.27 - 1463391.02 = 19522.25) is exactly the sum of the 9 rows that `lib/parse.awk` dropped because the amount had a thousands separator (e.g. `1,204.50`). The fix belongs in `lib/parse.awk` (or `lib/clean.awk`).

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   This regex rejects amounts like `1,204.50`. The row is then dropped at `lib/parse.awk:15` — `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"` — and `next` on line 16.
2. The log has 9 such drops (`logs/ingest-2026-11-30.log`), at lines 166, 322, 611, 754, 1025, 1203, 1463, 1605, 1786. Example, line 166: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   Amounts: 1,204.50; 2,310.00; 1,050.75; 3,999.99; 1,120.00; 1,486.20; 5,000.00; 1,333.33; 2,017.48.
   Sum = 19522.25, which matches the gap exactly (1482913.27 - 1463391.02 = 19522.25).
3. `logs/ingest-2026-11-30.log:2768` — `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266` (matches the reported out/totals.txt).
4. The ingest is silent about the loss: dropped rows go only to the log as WARN. `bin/ingest.sh:13` — `  | awk -f "$here/lib/parse.awk" 2>>"$log" \` and the run still succeeds and writes a total.
5. Other parse drops (36 of 45 in total): `bad date ""` (about 27 rows) and `empty id` (6 rows), e.g. line 15 `WARN  parse   row=107 dropped: bad date ""` and line 216 `WARN  parse   row=69 dropped: empty id`. They have no amount in the log, so I could not tell whether they hold real money (see open questions).
6. Dedupe warnings (`lib/dedupe.awk:6`, `print "WARN  dedupe  id=" id " dropped: duplicate id" > "/dev/stderr"`) are numerous. The README says mirror re-sends are expected, so I treated them as legitimate.
7. `lib/clean.awk` only strips CR, header lines and blank lines. It does not touch amounts. `lib/sum.awk:4` is `  total += $3`.

## Hypotheses
- Cause (high confidence, numerically proven): the amount regex does not accept `,` thousands separators. Fix: strip commas from `amount` before validating, for example `gsub(/,/, "", amount)` after the trim at `lib/parse.awk:5`, so that `print id, date, amount` emits a clean number. Alternative: do it in `lib/clean.awk`, but the semicolon-separated amount field is only split in parse.awk, so parse.awk is cleaner. A comma-as-decimal (European) format is unlikely, since the examples all use `.` for decimals.
- Test: build a small CSV with `id;date;payee;amount` rows including `1,204.50`, run `INGEST_LOG=/tmp/x sh bin/ingest.sh <dir> <outdir>`, and confirm the total includes it and no WARN is logged.

## Open questions
- The `bad date ""` and `empty id` drops (about 33 rows) might be real transactions with malformed rows, or junk. Since the 9 comma rows explain the gap exactly, they apparently carried no net amount, or the bank excludes them. Unverified, because the batch files are gone.
- Could any amount use other formats (a currency symbol, spaces, parentheses for negatives)? None showed up in this log.

## Where to look first
- `lib/parse.awk:5-17`: the amount validation and the place to normalize the amount.
- `bin/ingest.sh:11-15`: the pipeline. Consider failing or reporting loudly when rows are dropped.

## Not examined
- The ~2,700 DEBUG/ERROR lines (cache eviction, HTTP 503, mirror timeouts). They look like noise and are unrelated to the arithmetic gap, which is already fully explained.
- The git history (a single commit).
- I did not run the scripts, because there is no batch data.
