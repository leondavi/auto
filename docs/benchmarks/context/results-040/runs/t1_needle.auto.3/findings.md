# Findings: 2026-11-30 ledger total shortfall

**Summary:** The cause is proven. The shortfall is 1482913.27 − 1463391.02 = 19522.25. That equals exactly the sum of 9 amounts that `lib/parse.awk` dropped because they contain a thousands separator (e.g. `"1,204.50"`). The fix belongs in `lib/parse.awk`: remove the commas from the amount before the numeric check.

## Observations
- `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` rejects amounts with commas. Line 15 logs a warning and line 16 does `next`, so the row is dropped.
- The log shows 9 such drops:
  - logs/ingest-2026-11-30.log:166 `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
  - :322 `... row=40 dropped: amount "2,310.00" is not a number`
  - :611 `... row=64 dropped: amount "1,050.75" is not a number`
  - :754 `... row=80 dropped: amount "3,999.99" is not a number`
  - :1025 `... row=92 dropped: amount "1,120.00" is not a number`
  - :1203 `... row=101 dropped: amount "1,486.20" is not a number`
  - :1463 `... row=104 dropped: amount "5,000.00" is not a number`
  - :1605 `... row=55 dropped: amount "1,333.33" is not a number`
  - :1786 `... row=78 dropped: amount "2,017.48" is not a number`
  - These add up to 1204.50+2310.00+1050.75+3999.99+1120.00+1486.20+5000.00+1333.33+2017.48 = **19522.25**, the exact gap.
- logs/ingest-2026-11-30.log:2768 `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
- The log also has other drops: 29 `bad date ""`, 7 `empty id` and 374 `dedupe ... duplicate id`. The amounts above already account for the whole gap, so these drops look legitimate and should stay unchanged.

## Hypotheses
- Fix: in `lib/parse.awk`, after the trim on line 5, add `gsub(/,/, "", amount)` so `1,204.50` becomes `1204.50`. Keep the validation regex. Note that `sum.awk` would also misread `1,204.50` as 1 if the comma reached it.
- How to test: build a batch dir with a CSV (header `id;date;payee;amount`) that includes a row like `TX-1;2026-11-30;X;1,204.50`, then run `sh bin/ingest.sh <dir> <outdir>`.

## Open questions
- Can the source send other number formats, such as European `1.204,50`? This log shows none.

## Where to look first
- `lib/parse.awk` lines 4–17: the amount handling.

## Not examined
- I did not look at the dedupe or date/empty-id drops beyond counting them, because the amount drops alone match the gap to the cent.
