# Findings

**Summary:** Cause found. `lib/parse.awk` drops rows whose amount has a thousands separator (e.g. `"1,204.50"`). The 9 rows dropped this way add up to exactly 19522.25, which is the whole gap (1482913.27 − 1463391.02). The fix belongs in `lib/parse.awk`: remove the commas before validating, and don't drop these rows.

## Observations
- `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` is the check that fails for amounts containing commas. `lib/parse.awk:15` prints the warning and `next` drops the row.
- The log has 9 "not a number" drops. They are the only drops caused by the amount format:
  - logs/ingest-2026-11-30.log:166 `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
  - :322 `... row=40 dropped: amount "2,310.00" is not a number`
  - :611 `... row=64 dropped: amount "1,050.75" is not a number`
  - :754 `... row=80 dropped: amount "3,999.99" is not a number`
  - :1025 `... row=92 dropped: amount "1,120.00" is not a number`
  - :1203 `... row=101 dropped: amount "1,486.20" is not a number`
  - :1463 `... row=104 dropped: amount "5,000.00" is not a number`
  - :1605 `... row=55 dropped: amount "1,333.33" is not a number`
  - :1786 `... row=78 dropped: amount "2,017.48" is not a number`
  - Sum: 1204.50+2310.00+1050.75+3999.99+1120.00+1486.20+5000.00+1333.33+2017.48 = **19522.25**, exactly the reported gap.
- The other drops in the log are 29 `bad date ""` and 7 `empty id`, plus many `dedupe ... duplicate id` lines. The gap is fully explained without them, so they look like correct behaviour: junk rows and mirror re-sends. `lib/dedupe.awk` and `lib/sum.awk` look fine.
- Pipeline: `bin/ingest.sh:11-15` runs cat → clean.awk → parse.awk → dedupe.awk → sum.awk.

## Hypotheses
- Proven by the arithmetic: the shortfall is caused by the 9 comma-formatted amounts. Suggested fix in `lib/parse.awk`: after the trim at line 5, add `gsub(/,/, "", amount)`. Optionally make the check accept only well-formed groups, e.g. `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`, and strip the commas after that. sum.awk then adds the plain number.
- To test: build a temp batch dir holding a csv with the header `id;date;payee;amount`, plus a row like `TX-1;2026-11-30;X;1,204.50` and a normal row. Run `sh bin/ingest.sh <dir> <outdir>` and check that the total includes 1204.50.

## Open questions
- I couldn't check whether amounts like `"1.204,50"` (European format) ever occur; the log shows none. The batch files are gone.

## Where to look first
- `lib/parse.awk` lines 4–17: this is the only place that needs to change.

## Not examined
- The original batch CSVs (deleted). I only counted the log's DEBUG/INFO/cache/mirror lines; they don't affect the totals.
