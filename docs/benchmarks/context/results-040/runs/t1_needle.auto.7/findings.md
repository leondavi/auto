# Findings: 2026-11-30 ingest shortfall

**Summary:** Cause found. `lib/parse.awk` drops any amount written with a thousands separator (e.g. `1,204.50`). On 2026-11-30 it dropped 9 such rows, and they add up to **19522.25**. That is exactly the gap: 1482913.27 − 1463391.02 = 19522.25. The fix belongs in `lib/parse.awk`: remove the commas before checking the amount.

## Observations
1. `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`. The check rejects commas, and line 15 then drops the row (`print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`, then `next`).
2. The log has exactly 9 lines that say `dropped: amount ... is not a number`. Each one has a comma-grouped value, for example:
   - `logs/ingest-2026-11-30.log`: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
   - The other values: 2,310.00; 1,050.75; 3,999.99; 1,120.00; 1,486.20; 5,000.00; 1,333.33; 2,017.48.
   - Sum: 1204.50+2310.00+1050.75+3999.99+1120.00+1486.20+5000.00+1333.33+2017.48 = **19522.25**, which is the exact shortfall.
   - To list them: `awk '/dropped: amount/' logs/ingest-2026-11-30.log`
3. Other WARN lines (counts from awk): 374 `dedupe ... duplicate id`, 29 `bad date ""`, 7 `empty id`. There is also noise unrelated to parsing: upload, mirror and cache retries. These drops look intended (mirror re-sends and blank or garbage rows). The match in item 2 is exact, so they do not explain the gap.
4. Pipeline order: `bin/ingest.sh:11-15` runs clean → parse → dedupe → sum. `lib/sum.awk:4` (`total += $3`) would also misread `1,204.50` as 1, so the commas must be gone before sum runs.

## Hypotheses
- Proven by the arithmetic above. Suggested fix: in `lib/parse.awk`, after line 5, add `gsub(/,/, "", amount)` so the cleaned value passes line 14 and line 18 outputs it. Note: fields are split on `;`, so a comma inside the amount does not split the field.
- Test: make a temp batch dir with a CSV that has the header `id;date;payee;amount` and a row like `TX-1;2026-11-30;Foo;1,204.50`. Run `sh bin/ingest.sh <dir> <outdir>` and expect `total 1204.50`.

## Open questions
- Could a batch ever use a European format (`1.204,50`)? None appear in this log. Blindly removing commas would turn that into 1.20450. Maybe reject an amount if it still has a comma after the dot.
- Whether the bad-date and empty-id drops are correct is not settled. They are not needed to explain this gap.

## Where to look first
- `lib/parse.awk:4-17`: the amount normalisation and check.

## Not examined
- The original batch files are gone, so the fix can only be checked with synthetic input. I did not run the pipeline (investigation only).
