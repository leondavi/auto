# Findings

**Summary:** The cause is in `lib/dedupe.awk`, not the queue timeout. Dedupe treats orders as duplicates when they share customer, day and whole-dollar amount (`int(amount/100)`), when it should key on order_id. So two different orders from the same customer on the same day with amounts in the same dollar bucket get merged, and one is never billed. The fix is to key on `$1` (order_id). Resubmissions keep the same order id, so that alone removes true duplicates.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars, with no order id.
2. `lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`. A resubmission keeps its order id, so order_id is the correct dedupe key.
3. Northwind's case: `logs/worker.log` shows `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both give the key `northwind|2026-12-04|12`.
4. `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. This is the missing northwind order.
5. Other wrong drops, where the dropped id differs from the kept id (found with awk over billing.log):
   - `logs/billing.log:402`: `dedupe: dropped ORD-75833 as resubmission of ORD-75587`
   - `logs/billing.log:474`: `dedupe: dropped ORD-75970 as resubmission of ORD-75631`
   - `logs/billing.log:528`: `dedupe: dropped ORD-76084 as resubmission of ORD-76062`
   - `logs/billing.log:705`: `dedupe: dropped ORD-76432 as resubmission of ORD-76166`
   - `logs/billing.log:733` and `734` (twice, because ORD-76487 was itself resubmitted): `dedupe: dropped ORD-76487 as resubmission of ORD-75092`

   All other drops have the same id on both sides (for example `logs/billing.log:5`: `dedupe: dropped ORD-75004 as resubmission of ORD-75004`). Those are correct.
6. `logs/billing.log:737`: `dedupe done kept=1494 dropped=620`. The roughly 620 drops match the "over 600 timeouts": almost all are real resubmissions, which dedupe handles. The timeouts are a symptom and harmless. Raising QUEUE_TIMEOUT would only hide the collisions by making them rarer.

## Fix
In `lib/dedupe.awk:6`, change the key to `key = $1`. That should be the only change needed. Then rerun with something like `sh bin/nightly.sh <orders.csv>` (or `bin/replay.sh`) and check that ORD-76315 is billed and that each order id appears once.

## Hypotheses
- None outstanding. The cause is shown directly by the log lines above.

## Open questions
- I did not find an orders.csv for 2026-12-04 in the repo, so I did not run the pipeline. `bin/replay.sh` may rebuild the input from logs; I have not checked.

## Where to look first
- `lib/dedupe.awk` (the bug), `lib/queue.sh` (confirms the same id on resubmit), `bin/nightly.sh` (the pipeline order).

## Not examined
- `lib/price.awk`, `lib/invoice.awk`, `lib/validate.sh`, `lib/notify.sh`, `config/discounts.csv`, `logs/sync.log`, `docs/OPERATIONS.md`: not needed once the cause was confirmed.
