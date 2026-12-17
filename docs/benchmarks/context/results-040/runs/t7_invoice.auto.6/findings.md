# Findings: missing orders on 2026-12-04 invoices

**Summary:** The cause is the dedupe key in `lib/dedupe.awk`, not the queue timeout. The key is customer|day|whole-dollar amount, so two *different* orders from the same customer on the same day with the same dollar amount get merged into one. Resubmissions keep the same order_id, so the fix is to dedupe on `$1` (order_id). Timeouts only produce same-id resubmissions, and dedupe already handles those correctly.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key ignores order_id and truncates cents to dollars.
2. Northwind case: `logs/worker.log:5491` `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5505` `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both amounts truncate to 12, so the keys collide.
   `logs/billing.log:653` `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
3. Resubmissions after a timeout keep the same id, e.g. `logs/worker.log:259` / `:261` (ORD-75063 attempt=1 / attempt=2). Same-id drops look like `logs/billing.log:5` `... dedupe: dropped ORD-75004 as resubmission of ORD-75004`. These are correct.
4. All wrong drops (dropped id ≠ original id), found with `awk '/dedupe: dropped/ && $6 != $NF' logs/billing.log`:
   - billing.log:402 ORD-75833 as resubmission of ORD-75587
   - billing.log:474 ORD-75970 / ORD-75631
   - billing.log:528 ORD-76084 / ORD-76062
   - billing.log:653 ORD-76315 / ORD-76312
   - billing.log:705 ORD-76432 / ORD-76166
   - billing.log:733 and :734 ORD-76487 / ORD-75092 (ORD-76487 was resubmitted too, so it was dropped twice)
   That makes 6 distinct orders lost.
5. The pipeline is `bin/nightly.sh:9` `  | awk -f "$here/lib/dedupe.awk" \`, followed by price.awk and invoice.awk.

## Hypotheses
- Fix: in `lib/dedupe.awk`, set `key = $1`. The log message can stay as it is. To test, run `sh bin/replay.sh` (it rebuilds submits from worker.log, see bin/replay.sh:5) through the pipeline. Expect 0 drops where the ids differ, and northwind billed for both ORD-76312 and ORD-76315. I have not run this.

## Open questions
- Whether a given order_id can ever be resubmitted with a different amount. In the cases I checked the amounts were identical.
- I did not read the exact interface of bin/replay.sh or nightly.sh (inputs and outputs).

## Where to look first
- `lib/dedupe.awk` (the bug, line 6)
- `bin/nightly.sh`, `bin/replay.sh` (to verify the fix)

## Not examined
- price.awk, invoice.awk, queue.sh, validate.sh, notify.sh, docs/OPERATIONS.md, sync.log. The evidence points fully at the dedupe step, so I did not read these closely.
