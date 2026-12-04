# Findings

- **Summary:** The shortfall (1482913.27 - 1463391.02 = 19522.25) is exactly explained by 9 rows whose amounts contain thousands separators (e.g. `1,204.50`); `lib/parse.awk` rejects them as "not a number" and drops them. Fix belongs in `lib/parse.awk`. Nothing was changed in the repo.

## Observations

1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   Strict numeric regex has no allowance for `,`. A row with amount `1,204.50` fails and is dropped at
   `lib/parse.awk:15` — `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`.
2. The log has 9 such warnings (e.g. `logs/ingest-2026-11-30.log:166`:
   `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`; also lines 322 ("2,310.00"), 611 ("1,050.75"), 754, 1025, 1203, 1463, 1605, 1786).
   Verified with awk: stripping commas from the 9 quoted amounts and summing gives **19522.25**, exactly the gap to the bank total.
   (`grep -o 'amount "[^"]*"' logs/*.log | awk -F'"' '{g=$2; gsub(",","",g); s+=g} END{printf "%.2f\n",s}'`)
3. Log end: `logs/ingest-2026-11-30.log:2768` — `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266` matches the reported out/totals.txt. Final line says `done    exit=0 rows_read=48685`: the run exits 0 despite dropped rows, so nothing flags the loss.
4. Pipeline: `bin/ingest.sh:11-15` is clean.awk -> parse.awk -> dedupe.awk -> sum.awk. `lib/sum.awk` just does `total += $3`, so a cleaned numeric amount would be summed correctly. Note `lib/parse.awk:4` takes `$4` as amount, `FS=";"`, so a comma is not a field-separator issue — the comma is inside the amount field.
5. Dedupe is not implicated: 374 `dedupe` warnings, README says ids are unique across batches, mirror re-sends are legitimately dropped (`lib/dedupe.awk:5` `if (seen[id]++) {`).

## Hypotheses

- Cause (strongly supported, numerically exact): thousands-separator amounts are dropped by `parse.awk:14`. Fix: strip `,` from `amount` before validation (e.g. `gsub(/,/, "", amount)` after line 5) so `print id, date, amount` at line 18 emits a clean number. Test: feed a CSV row `TX-1;2026-11-30;Acme;1,204.50` through `awk -f lib/clean.awk | awk -f lib/parse.awk | awk -f lib/dedupe.awk | awk -f lib/sum.awk` — expect total 1204.50, no WARN.
- Caveat for the fixer: a locale with comma as decimal (`12,50`) would be misread if stripped; all 9 observed cases are `N,NNN.NN` (US style), so consider only accepting `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$` for the comma form.

## Open questions

- 29 `bad date ""` and 7 `empty id` drops: amounts are unknown (batch files are gone), so I can't tell if they are legit junk rows or lost money. They don't affect the explained gap (the 9 comma rows account for it to the cent), so they are probably legit blank/malformed rows, but unverified. Empty date could mean a shifted field (e.g. payee containing `;`) — untested.
- Whether the bank's figure could also include these; the exact match suggests not.

## Where to look first

- `lib/parse.awk` lines 5 and 14 — the fix.
- `bin/ingest.sh` — optionally, make dropped-row counts non-silent (exit code / summary); out of scope for the minimal fix.

## Not examined

- `git log`/history of parse.awk (not needed; the numerics settle it).
- The rest of the 2770-line log beyond WARN/ERROR greps; the `ERROR upload 503`, `mirror timeout`, `cache stale entry` lines look like noise (retries/evictions) and none changed counts.
- No repro run was possible: the batch files are deleted and no repro.sh exists.
