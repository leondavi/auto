# Findings

**Summary:** The orders go missing because of the dedupe step, not the queue timeout. `lib/dedupe.awk` treats two orders as the same when they share customer, day and whole-dollar amount. It should match on order id. Because of this, 6 distinct orders (7 drop lines) were wrongly dropped on 2026-12-04, including northwind's ORD-76315. Fix: key dedupe on order id (`$1`) alone. Leave QUEUE_TIMEOUT alone.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|amount in dollars. The order id is not part of it.
2. `lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`. A resubmission always carries the same order id, so `$1` is the correct key.
3. Northwind's two small orders: `logs/worker.log:5491` `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5505` `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both amounts give int(x/100)=12, so they get the same key.
4. `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
5. Every drop where the two ids differ (found with awk comparing field 6 to the last field):
   - billing.log:402 ORD-75833 dropped as a resubmission of ORD-75587
   - billing.log:474 ORD-75970 dropped as a resubmission of ORD-75631
   - billing.log:528 ORD-76084 dropped as a resubmission of ORD-76062
   - billing.log:653 ORD-76315 dropped as a resubmission of ORD-76312
   - billing.log:705 ORD-76432 dropped as a resubmission of ORD-76166
   - billing.log:733 and billing.log:734: `dedupe: dropped ORD-76487 as resubmission of ORD-75092`. This appears twice because ORD-76487 was resubmitted.

   All other drop lines have matching ids (e.g. billing.log:5 `dropped ORD-75004 as resubmission of ORD-75004`); those are real resubmissions and should still be dropped.
6. `bin/nightly.sh:8-12` runs validate.sh, then dedupe.awk, price.awk, invoice.awk and sort.

## Hypotheses
- Fix: in `lib/dedupe.awk:6`, use `key = $1`. To test, run `sh bin/nightly.sh <orders.csv>` on input containing northwind 1240 and 1290 orders (different ids) plus one repeated id. Both distinct orders should be billed, and the repeat should be billed once.

## Open questions
- No orders CSV for the night is in the repo. A test input would have to be built from the worker.log `submit` lines.
- I did not check whether an order could be resubmitted with a different amount.

## Where to look first
- `lib/dedupe.awk`: the fix (one line).
- `lib/queue.sh`: confirms that resubmissions keep the same order id.

## Not examined
- price.awk, invoice.awk, validate.sh, notify.sh, replay.sh, sync.log and docs/OPERATIONS.md. The evidence above fully explains the missing orders.
