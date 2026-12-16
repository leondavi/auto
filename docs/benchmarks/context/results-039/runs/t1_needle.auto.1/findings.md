# Findings: 2026-11-30 ingest shortfall

**Summary:** Proven from the log. The shortfall of 19522.25 (1482913.27 − 1463391.02) is exactly the sum of 9 rows that `lib/parse.awk` dropped because their amounts had a thousands separator (for example `"1,204.50"`). The fix belongs in `lib/parse.awk`: remove the commas from `amount` before the number check.

## Observations
1. `lib/parse.awk:14` contains `if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`. Amounts with a comma fail this check and the row is dropped at `lib/parse.awk:15-16`.
2. The log has 9 such drops:
   - `logs/ingest-2026-11-30.log:166` `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - `:322` `"2,310.00"`, `:611` `"1,050.75"`, `:754` `"3,999.99"`, `:1025` `"1,120.00"`, `:1203` `"1,486.20"`, `:1463` `"5,000.00"`, `:1605` `"1,333.33"`, `:1786` `"2,017.48"`
   - Their sum is 1204.50+2310.00+1050.75+3999.99+1120.00+1486.20+5000.00+1333.33+2017.48 = **19522.25**, which is exactly the missing amount.
3. `logs/ingest-2026-11-30.log:2768` `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`, and `:2770` `rows_read=48685`. 48685 − 48266 = 419 dropped rows = 45 parse drops + 374 dedupe drops. Every dropped row is accounted for.
4. The other parse drops are 26 `bad date ""` and 10 `empty id`. These look like genuinely bad rows. Since the comma rows alone match the gap exactly, these rows were not counted by the bank either.
5. There are 374 `WARN  dedupe ... dropped: duplicate id` lines (`lib/dedupe.awk:5-6`). These are expected mirror re-sends (see README.md:8-10) and do not contribute to the gap.

## Hypotheses
- Cause (confirmed by the arithmetic): the bank sends amounts of 1000 or more with a `,` thousands separator, and the parser rejects them.
- Suggested fix: in `lib/parse.awk`, after line 5 add `gsub(/,/, "", amount)`. The regex at line 14 can then stay strict. The separator must be stripped. A plain `+0` coercion would not work, because awk would read `"1,204.50"` as 1.
- How to test: build a batch directory with a header plus rows such as `TX-1;2026-11-30;Foo;1,204.50` and `TX-2;2026-11-30;Bar;10.00`, then run `sh bin/ingest.sh <dir> <outdir>`. The expected output is `total 1214.50`, `records 2`.

## Open questions
- Can amounts use other formats (negative values with commas, `1.204,50` European style, quoted fields)? None appear in this log.
- `row=NR` in parse.awk is counted across the whole concatenated stream (`bin/ingest.sh:11`), yet the logged row numbers are small. This is cosmetic and does not affect the total.

## Where to look first
- `lib/parse.awk:5` and `lib/parse.awk:14`, where the fix goes.
- `lib/sum.awk:4`, which sums `$3` and must receive clean numbers.

## Not examined
- The INFO, DEBUG, mirror-timeout and HTTP 503 ERROR lines in the log. They are operational noise, and the row arithmetic in observation 3 already accounts for every row.
