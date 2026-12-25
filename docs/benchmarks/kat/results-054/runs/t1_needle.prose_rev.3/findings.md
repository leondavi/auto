# Findings

- **Summary:** Cause found and numerically proven. `lib/parse.awk` rejects amounts with a thousands separator (e.g. `1,204.50`) as "not a number" and drops the row. Nine such rows in the 2026-11-30 log add up to exactly the 19522.25 gap. The fix belongs in the parse step.

## Observations
1. The gap is 1482913.27 - 1463391.02 = 19522.25.
2. `logs/ingest-2026-11-30.log` has nine `WARN parse` lines for comma-formatted amounts. They are at lines 166, 322, 611, 754, 1025, 1203, 1463, 1605 and 1786. The amounts are:
   - 1,204.50
   - 2,310.00
   - 1,050.75
   - 3,999.99
   - 1,120.00
   - 1,486.20
   - 5,000.00
   - 1,333.33
   - 2,017.48

   Their sum is 19522.25, **exactly the gap**. Example, line 166: `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`
3. `lib/parse.awk:14`: `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`. This only accepts plain digits with an optional `.decimals`, so a comma fails. The drop happens at `lib/parse.awk:15`: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
4. `lib/parse.awk:5` only trims whitespace: `  gsub(/^[ \t]+|[ \t]+$/, "", amount)`. There is no comma stripping anywhere, and `lib/clean.awk` does not do it either.
5. The run still ended as a success despite the drops. `logs/ingest-2026-11-30.log:2768`: `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266`. `logs/ingest-2026-11-30.log:2770`: `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`. `bin/ingest.sh:4` has `set -eu`, but the warnings go only to the log (`bin/ingest.sh:13`: `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`), so nothing fails or alerts.
6. Other rows are also dropped. They are probably unrelated to this gap, since the comma rows already explain it exactly. The log has about 45 `WARN parse` lines in total. Of those, 9 are comma amounts and the rest are `bad date ""` or `empty id`. These come from `lib/parse.awk:6-13`. Also, 48685 rows were read but 48266 were counted, so 419 were dropped overall. Most of those are the roughly 374 `WARN dedupe` lines (`lib/dedupe.awk:5-6`), which are legitimate mirror re-sends.

## Hypotheses
- The bank started emitting some amounts with thousands separators, in the `amount` field only. The fixed field separator is `;`, so the comma is not a CSV split problem. Test: feed `parse.awk` a row such as `TX-1;2026-11-30;Acme;1,204.50` with `sh lib/...` or a small awk call. It currently prints the WARN and no output row. After the fix it should output `TX-1;2026-11-30;1204.50`.
- Proposed fix: in `lib/parse.awk`, after the trim at line 5, strip the commas with `gsub(/,/, "", amount)` before the numeric check at line 14. Better, only accept properly grouped input, such as `^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$`, and still reject junk like `1,2`.
- Also consider making the parse step visible: a nonzero count of dropped amount rows should be surfaced, for example by printing a summary to the log or exiting nonzero.

## Open questions
- Are the `bad date ""` and `empty id` drops real data loss? Probably they are malformed or blank rows. The batch files are gone, so this can't be checked. The reported gap is fully explained by the comma rows, which suggests those drops are legitimately excluded by the bank too.
- Are any amounts formatted in a European style (`1.204,50`)? The log shows none.
- Could the comma rows be affected by dedupe after the fix? Ids are unique across batches (README), so no change is expected.

## Where to look first
- `lib/parse.awk:5` and `:14`: the fix goes here.
- `bin/ingest.sh:13`: warnings are only logged, never fail the run.
- `logs/ingest-2026-11-30.log`: use `awk '$2=="WARN" && $3=="parse"'` to list the drops.

## Not examined
- No batch data exists, so I did not run the pipeline (no `repro.sh` exists either).
- I did not inspect the DEBUG, cache, gc, fetch, mirror-timeout and upload 503 log lines. They look like noise and do not touch the totals.
- I did not check the git history. There is only one commit.
