# Findings: missing orders on 2026-12-04 invoices

**Summary:** Root cause found. The dedupe step (`lib/dedupe.awk`) identifies resubmissions by customer + day + amount rounded down to whole dollars, not by order_id. Different orders from the same customer on the same day that fall in the same dollar bucket get merged, so one is dropped. Queue timeouts only create true duplicates, which have the same order_id. They are harmless and are not the cause. The fix is to key dedupe on order_id (`$1`). Do not raise the queue timeout.

## Observations
1. `lib/dedupe.awk:6` — `  key = $2 "|" $3 "|" int($4 / 100)` builds the key from customer|day|dollars and ignores order_id (`$1`). The header comment also says the timeouts resend the *same order* (`lib/dedupe.awk:1-2`), so order_id is the right key.
2. `logs/billing.log` has 620 "dedupe: dropped" lines. In 613 of them the dropped id matches the kept id (true resubmissions, which is correct). In **7** they differ (wrong drops):
   - `logs/billing.log:653` — `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312` ← **northwind**. In worker.log ORD-76312 has amount=1240 and ORD-76315 has amount=1290. Both become `int(/100)=12`.
   - `logs/billing.log:402` — `... dropped ORD-75833 as resubmission of ORD-75587` (krusty, 119672 vs 119689)
   - `logs/billing.log:474` — `... dropped ORD-75970 as resubmission of ORD-75631`
   - `logs/billing.log:528` — `... dropped ORD-76084 as resubmission of ORD-76062`
   - `logs/billing.log:705` — `... dropped ORD-76432 as resubmission of ORD-76166`
   - `logs/billing.log:733` and `:734` — `... dropped ORD-76487 as resubmission of ORD-75092` (adventure, 361814 vs 361843; logged twice because ORD-76487 was itself resubmitted)
3. Worker log evidence for northwind, from `logs/worker.log` (found with awk):
   `2026-12-05T07:16:12Z worker[3] INFO  submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   `2026-12-05T07:17:40Z worker[1] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
4. Pipeline: `bin/nightly.sh:8-12`, validate.sh → dedupe.awk → price.awk → invoice.awk → sort.

## Hypotheses
- This is proven from the logs. To test: change line 6 to `key = $1` and rerun `sh bin/nightly.sh <orders.csv>` (or `sh bin/replay.sh`, not read) on input that has two distinct same-dollar orders plus a resubmitted copy. Expect both distinct orders to be billed once and the copy to be dropped.

## Open questions
- Whether a resubmission can ever arrive with a different order_id. The worker log shows retries keep the same order= value with attempt=2, so probably not.
- No orders.csv was found in the repo, so the full pipeline was not rerun.

## Where to look first
- `lib/dedupe.awk:6`: the only change needed. Update the stderr message if it helps.

## Not examined
- price.awk, invoice.awk, validate.sh, queue.sh, notify.sh, replay.sh, sync.log, docs/OPERATIONS.md. The logs fully explain the bug, so these were not needed.
