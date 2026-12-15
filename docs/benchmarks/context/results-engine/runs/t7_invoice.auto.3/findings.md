# Findings: missing orders on 2026-12-04 invoices

**Summary:** Root cause found (from reading the code and logs; the pipeline was not run). `lib/dedupe.awk` decides that two rows are the same order by comparing customer, day and whole dollars. It does not compare the order ID. So two different small orders from the same customer on the same day with the same dollar amount are merged, and one of them is dropped. The fix belongs in `lib/dedupe.awk`: compare by order ID (`$1`). The queue timeout has nothing to do with the loss.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars. The order ID (`$1`) is not part of it.
2. `lib/dedupe.awk:7-9`: a row whose key was already seen is dropped (`next`) and logged as `dedupe: dropped <id> as resubmission of <id>`.
3. The two small northwind orders that day:
   - `logs/worker.log:5491`: `2026-12-05T07:16:12Z worker[3] INFO  submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - `logs/worker.log:5505`: `2026-12-05T07:17:40Z worker[1] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   - Both amounts give int(amount/100) = 12, so the keys are the same and ORD-76315 is dropped as a "resubmission" of ORD-76312.
4. A real resubmission keeps the same order ID, for example `logs/worker.log:2653/2655/2657` (ORD-75646, attempts 1, 2 and 3, same amount). Comparing by `$1` alone therefore still removes timeout duplicates.
5. `lib/validate.sh:6` already rejects rows with an empty ID, so `$1` can be used as the key.
6. Pipeline order is in `bin/nightly.sh:8-12`: validate, then dedupe, price, invoice, sort.

## Hypotheses
- Fix: in `lib/dedupe.awk:6`, use `key = $1`, and update the comment at lines 1-3. To test, write a CSV with ORD-76312 and ORD-76315 (northwind, 2026-12-04, 1240 and 1290) plus ORD-75646 three times. Run `sh bin/nightly.sh test.csv`. Expect 3 orders billed, with ORD-75646 counted once.
- If the order IDs are not unique per order, a safer key would be the ID plus the exact amount. Nothing in the logs suggests this is needed.

## Open questions
- I did not check whether the 2026-12-04 `billing.log` line (`logs/billing.log:760`, `orders=36`) lags behind later submits. The billing run at 05:05 is earlier than many worker submits, so the timing between billing and the worker may be a separate issue. Check `logs/billing.log` and `logs/sync.log`.
- No `orders.csv` for that night is in the repo, so I did not run the pipeline.

## Where to look first
- `lib/dedupe.awk`: the bug and the fix.
- `bin/replay.sh`: may be useful for re-running last night; I did not read it.

## Not examined
`lib/price.awk`, `lib/invoice.awk`, `lib/queue.sh`, `lib/notify.sh`, `bin/replay.sh`, `docs/OPERATIONS.md`, `logs/sync.log`. I skipped them because the dedupe key fully explains the reported northwind loss.
