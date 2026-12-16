# Findings

**Summary:** The shortfall (1482913.27 − 1463391.02 = 19522.25) is explained exactly by 9 rows that `lib/parse.awk` dropped because the amount had a thousands separator (e.g. `"1,204.50"`). The fix belongs in the amount handling in `lib/parse.awk`.

## Observations

1. `lib/parse.awk:14` — the amount validation regex rejects thousands separators:
   `  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {`
   `lib/parse.awk:15` logs and drops the row:
   `    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"`
   `lib/parse.awk:16` is `    next`, so the money silently leaves the total.
2. `logs/ingest-2026-11-30.log` has exactly 9 `dropped: amount` WARN lines, all with comma-grouped amounts (log line: amount):
   - 166: `"1,204.50"`
   - 322: `"2,310.00"`
   - 611: `"1,050.75"`
   - 754: `"3,999.99"`
   - 1025: `"1,120.00"`
   - 1203: `"1,486.20"`
   - 1463: `"5,000.00"`
   - 1605: `"1,333.33"`
   - 1786: `"2,017.48"`
   I computed their sum with awk: 1204.50+2310.00+1050.75+3999.99+1120.00+1486.20+5000.00+1333.33+2017.48 = **19522.25**. That equals the reported gap to the cent. The log line numbers are file lines, not the `row=` values. `row=` is the awk NR in the parse stage, which is the stream position across all concatenated files, so it can't be traced back to a batch file now.
3. `logs/` last lines: `2026-11-30T03:11:40Z INFO  sum     total=1463391.02 records=48266` and `2026-11-30T03:11:42Z INFO  done    exit=0 rows_read=48685`. The total matches out/totals.txt, and the run exited 0 despite the drops. There is no summary of drops by reason.
4. `lib/sum.awk:4` — `  total += $3` — would also silently treat a comma string as its leading number (`"1,204.50"` becomes 1). So the comma must be removed in parse, before the sum. Also, `lib/parse.awk:18` `print id, date, amount` emits the amount unchanged.
5. `bin/ingest.sh:13` — `  | awk -f "$here/lib/parse.awk" 2>>"$log" \` — all drops go only to the warning stream. With `INGEST_LOG` unset, they go to /dev/stderr.
6. Other drops in the log are not part of this gap. `lib/parse.awk:7` (empty id) and `:11` (bad date `""`) also drop rows (`WARN  parse   row=69 dropped: empty id`, `WARN  parse   row=107 dropped: bad date ""`). Those are separate counts. Their amounts are unknown because the batch files are gone. Dedupe drops (374 `WARN  dedupe  id=... dropped: duplicate id`, from `lib/dedupe.awk:6`) are expected by design per README ("mirror re-sends rows").

## Hypotheses

- **Cause (very likely, numerically proven):** the bank files sometimes write amounts with a `,` thousands separator and `parse.awk:14` doesn't accept them. Fix: in `lib/parse.awk`, after the trim at line 5, strip thousands commas (e.g. `gsub(/,/, "", amount)`, ideally only when it matches `^-?[0-9]{1,3}(,[0-9]{3})+(\.[0-9]+)?$`) before the validation at line 14. Then `print id, date, amount` outputs the clean number.
- Test: build a small batch dir with a header line, one normal row and rows like `TX-1;2026-11-30;Acme;1,204.50`, run `sh bin/ingest.sh <dir> <outdir>`, and check that the total includes 1204.50 and the stderr has no drop WARN for it.
- Caution: the field separator is `;`, so a comma in the amount is not a CSV delimiter problem. A European decimal comma (`12,50`) is a different case. All 9 observed values have `,ddd.dd` form, so those are thousands separators, but the code should not guess at ambiguous forms like `1,50`. Those should still be rejected and logged.

## Open questions

- Whether the empty-id and bad-date drops (about 36 total: 45 parse WARNs − 9 amount) carried real money. The log has no amounts for them, and the batch files are deleted. The 19522.25 gap is fully explained by the 9 amount rows, which suggests those other rows are genuinely invalid, but this can't be confirmed.
- Whether negative comma amounts (`-1,204.50`) occur. None are in the log, and the regex fix should allow for them anyway.
- Whether the bank statement counts duplicates the same way. The numbers match without needing that, so likely yes.

## Where to look first

- `lib/parse.awk:5-18` — the cause and the place to fix it.
- `bin/ingest.sh:11-15` — pipeline order (clean → parse → dedupe → sum). No change is needed here, though a drop count in the totals output would help.
- `lib/sum.awk` — optional hardening only.

## Not examined

- Everything else in `logs/ingest-2026-11-30.log` (fetch/cache/gc/upload/mirror noise, 503 retries, stale-cache ERRORs). These look unrelated: the `ERROR cache` and `ERROR upload` lines are about caching and the archive upload, and the per-batch `accepted=`/`dropped=` counts are consistent with the parse WARNs. I did not reconcile every batch's `rows=` against `accepted+dropped`.
- No tests or repro script exist in the repo (I did not create any), and I did not run the pipeline, since the batch files are gone.
