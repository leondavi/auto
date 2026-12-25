# Findings

**Summary:** The cause is proven arithmetically. `lib/parse.awk` rejects amounts with thousands separators (e.g. `1,204.50`) as "not a number" and drops those rows. The 9 such rows logged on 2026-11-30 sum to exactly 19522.25, which is the whole gap (1482913.27 − 1463391.02).

## Observations
1. `lib/parse.awk:14` — `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   The regex allows no comma. The next line is `lib/parse.awk:15`: `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`. The row is then dropped with `next`.
2. The log has 9 lines `WARN  parse   row=N dropped: amount "X,XXX.XX" is not a number`, for example `logs/ingest-2026-11-30.log` line with `2026-11-30T02:04:40Z WARN  parse   row=72 dropped: amount "1,204.50" is not a number`.
   Others: 2,310.00; 1,050.75; 3,999.99; 1,120.00; 1,486.20; 5,000.00; 1,333.33; 2,017.48.
   Summing them with commas stripped (`awk '/dropped: amount/ {split($0,a,"\""); v=a[2]; gsub(",","",v); s+=v} END{printf "%.2f\n", s}'`) gives **19522.25**. That equals the discrepancy exactly. All 9 amounts are positive.
3. The final log lines are `INFO  sum     total=1463391.02 records=48266` and `INFO  done    exit=0 rows_read=48685`. The run exits 0 despite the drops, so nothing fails loudly.
   `bin/ingest.sh:13` — `  | awk -f "$here/lib/parse.awk" 2>>"$log" \`. Parse warnings only go to the log, and the total gives no hint that rows were dropped.
4. Other drops are not the cause:
   - 45 parse WARNs in total: 9 amount, and the rest `bad date ""` or `empty id`.
   - 374 dedupe WARNs (`lib/dedupe.awk:5` — `  if (seen[id]++) {`), which are expected mirror re-sends.
   - The README says ids are unique across batches, so dedupe by id is fine.
   - The ERROR cache and ERROR upload lines look like noise. The upload error is an HTTP 503 on the archive, retried, and the log later reports `out/totals.txt archived`.
5. `bin/ingest.sh:11` — `cat "$src"/*.csv \`. `lib/clean.awk:2` strips `\r`. Neither is implicated by the evidence.

## Hypotheses
- Proven (arithmetic match): fix `lib/parse.awk` to accept thousands separators in the amount, then strip the commas before output so `lib/sum.awk:4` (`total += $3`) gets a plain number.
  - Suggested regex: `/^-?[0-9]{1,3}(,[0-9]{3})*(\.[0-9]+)?$|^-?[0-9]+(\.[0-9]+)?$/`, followed by `gsub(/,/, "", amount)` before `print id, date, amount` (line 18).
  - Test: build a small CSV with a `1,204.50` row and check that `sh bin/ingest.sh <dir> <out>` gives a total including it. Also check that plain rows are unchanged.
- Possible, unproven: the `bad date ""` and `empty id` drops (36 rows) may also hide real money. Their amounts are not in the log, so they can't be quantified. The 9 comma rows already explain the gap to the cent, so these are probably legitimately invalid rows.

## Open questions
- Is the comma always a thousands separator (US style)? Or could some bank files use European format such as `1.204,50`? That would also be rejected, and ambiguity is possible. All 9 observed cases are US style.
- Should unparseable rows fail the run, or at least be summarised in `totals.txt` (for example a `dropped` count)? That is a design choice for the fixer.
- Whether the `bad date ""` rows come from a quoted-field or a column-shift problem. I could not tell, because the batch files are gone.
- The `bin/ingest.sh` line 13 and 14 `2>>"$log"` redirection: `INGEST_LOG` defaults to `/dev/stderr`. I did not check how the real nightly job sets it.

## Where to look first
- `lib/parse.awk:14-18`: the amount validation and output. This is the fix location.
- `lib/sum.awk`: no change needed if parse emits plain numbers.
- `bin/ingest.sh`: optional hardening only (non-zero exit or a dropped-row count).

## Not examined
- The DEBUG fetch/cache/gc and mirror-timeout log lines (about 1,400): they look like noise and don't touch row counts. I only counted them by category.
- The `.git` history: it has a single commit, so there is nothing to diff.
- I did not run `bin/ingest.sh` or reproduce the run, because there is no batch data. The match was shown by summing the log amounts.
