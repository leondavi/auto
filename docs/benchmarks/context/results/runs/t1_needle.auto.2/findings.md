# Findings: 2026-11-30 ingest shortfall

**Summary:** Proven. `lib/parse.awk` throws away rows whose amount has a thousands separator, such as `1,204.50`. On 2026-11-30 it dropped 9 such rows, and their amounts add up to exactly 19522.25. That is the gap between the bank total (1482913.27) and ours (1463391.02). The fix belongs in `lib/parse.awk`: strip commas from the amount before it is checked.

## Observations
1. `lib/parse.awk:13` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {` — this pattern rejects any amount containing a comma, and line 14 then logs `dropped: amount ... is not a number` and skips the row.
2. The log has 9 such drops, for example `logs/ingest-2026-11-30.log:166` — `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number` and `:322` — `... amount "2,310.00" is not a number`. The full list of amounts is 1,050.75, 1,120.00, 1,204.50, 1,333.33, 1,486.20, 2,017.48, 2,310.00, 3,999.99, 5,000.00. With commas removed they total **19522.25**, and 1482913.27 − 1463391.02 = 19522.25 exactly. I got the total with `grep 'not a number' logs/ingest-2026-11-30.log | awk -F'"' '{a=$2; gsub(/,/,"",a); s+=a} END{printf "%.2f\n",s}'`.
3. Other drops in the log do not account for the gap:
   - There are 374 `dedupe ... duplicate id` lines. The README says ids are unique across batches and that mirror re-sends are expected, so dropping these is correct.
   - The `bad date ""` and `empty id` drops (e.g. `:15`, `:216`) look like junk or blank rows. Because the comma amounts alone match the gap exactly, these rows can't be real money.
4. `bin/ingest.sh` pipes the files through clean → parse → dedupe → sum. `lib/sum.awk` adds up `$3` and has no problems.

## Hypotheses
- No open hypothesis; the cause is the regex in observation 1. Suggested fix: in `parse.awk`, after trimming, run `gsub(/,/, "", amount)` before the regex check. A stricter option is to accept `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` and then remove the commas. The amount is printed after the check (line 17), so the normalized value is what reaches `sum.awk`.
- To test: make a temporary directory with a CSV that has the header `id;date;payee;amount` and a row such as `TX-1;2026-11-30;X;1,204.50`, then run `sh bin/ingest.sh <dir> <outdir>`. The total should be 1204.50 and the record count 1.

## Open questions
- Can amounts ever use a European format, such as `1.204,50`? Nothing in the log suggests it, since every dropped value uses commas for thousands. A plain comma strip would read such an amount wrongly.
- Are quoted amounts or currency symbols possible? None appear in the log.

## Where to look first
- `lib/parse.awk` lines 6–15: amount trimming and validation. This is the only place to change.

## Not examined
- Every individual DEBUG/INFO line in the log (fetch, cache, gc, mirror timeouts). These are operational noise and play no part in the total.
- There is no test suite or `repro.sh` in the repo.
