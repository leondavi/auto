# Findings: 2026-11-30 ingest shortfall

**Summary:** The shortfall is fully explained. The bank total minus ours is 1482913.27 − 1463391.02 = **19522.25**. That equals the sum of the 9 amounts that `lib/parse.awk` dropped because they contain a thousands-separator comma (e.g. `1,204.50`). The fix belongs in `lib/parse.awk`: strip the commas before validating the amount.

## Observations
- `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`. This regex rejects comma-grouped amounts, and line 15 then drops the row with a warning.
- The log has 9 such drops:
  - logs/ingest-2026-11-30.log:166 `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
  - :322 `... row=40 dropped: amount "2,310.00" is not a number`
  - :611 `... row=64 dropped: amount "1,050.75" is not a number`
  - :754 `... row=80 dropped: amount "3,999.99" is not a number`
  - :1025 `... row=92 dropped: amount "1,120.00" is not a number`
  - :1203 `... row=101 dropped: amount "1,486.20" is not a number`
  - :1463 `... row=104 dropped: amount "5,000.00" is not a number`
  - :1605 `... row=55 dropped: amount "1,333.33" is not a number`
  - :1786 `... row=78 dropped: amount "2,017.48" is not a number`
  - The sum of these is 19522.25, the exact gap.
- logs/ingest-2026-11-30.log:2768 `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`
- The other drops look legitimate and are not part of the gap: 374 "duplicate id" (`lib/dedupe.awk:6`, mirror re-sends), 29 "bad date \"\"", 7 "empty id", and many "mirror timeout" lines.
- `bin/ingest.sh:11-15` is a pipeline of clean → parse → dedupe → sum. `sum.awk:4` does `total += $3`. awk would read "1,204.50" as 1, so the commas must be stripped before the value reaches sum.

## Fix (recommended)
In `lib/parse.awk`, after line 5 (the trim), add `gsub(/,/, "", amount)`. Optionally make the check stricter so it accepts only well-formed grouping, e.g. `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$` before stripping. Do not use `,` as a decimal separator: every sample here is in the `1,234.56` format.

## Hypotheses
None remaining; the arithmetic matches to the cent.

## Open questions
- The batch CSVs are gone, so we can't re-run the night. Test with a small synthetic CSV (header `id;date;payee;amount`) that includes a `1,204.50` row: `sh bin/ingest.sh <dir> <outdir>`.
- Could amounts be quoted (e.g. `"1,204.50"`)? The log shows no quotes inside the value, so probably not.

## Where to look first
- `lib/parse.awk` (lines 4-17): the only place amounts are validated.

## Not examined
- The 374 duplicate-id and 29 bad-date drops. They are not needed to explain the gap, and the numbers already reconcile exactly.
