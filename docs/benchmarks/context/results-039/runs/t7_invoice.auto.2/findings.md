# Findings

**Summary:** Proven cause: `lib/dedupe.awk` treats two orders as duplicates when they share customer, day and whole-dollar amount (`int(amount/100)`), not when they share an `order_id`. So different orders with close amounts get dropped. Queue timeouts only create true resubmissions, which have the same order_id. The fix belongs in `lib/dedupe.awk`: key on `$1` (order_id). Raising the queue timeout would not help.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key has no order_id, and the amount is truncated to dollars.
2. `lib/dedupe.awk:1-2` says resubmissions are "one order can arrive two or three times". A resubmission keeps its order_id, as in `logs/worker.log:259`/`:261` (ORD-75063 attempt=1 and attempt=2, same amount).
3. In `logs/billing.log` almost every drop is `dropped X as resubmission of X` (same id), which is correct. These 7 lines drop a *different* order (found with awk `$6 != $NF`):
   - `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. This is northwind:
     - `logs/worker.log:5491`: `2026-12-05T07:16:12Z worker[3] INFO  submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
     - `logs/worker.log:5505`: `2026-12-05T07:17:40Z worker[1] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
     - 1240 and 1290 cents both truncate to 12 dollars, so the key collides.
   - Others: `:402` ORD-75833 vs ORD-75587 (krusty 119672 / 119689), `:474` ORD-75970 vs ORD-75631 (fourthcoffee), `:528` ORD-76084 vs ORD-76062 (globex), `:705` ORD-76432 vs ORD-76166 (aperture), `:733` and `:734` ORD-76487 vs ORD-75092 (adventure; it was dropped twice because ORD-76487 was itself resubmitted). That makes 6 distinct orders lost in total.
4. `bin/nightly.sh:8-12`: the pipeline is validate, then dedupe, then price, then invoice, then sort. Dedupe is the only stage that drops rows.

## Hypotheses
- Fix: in `lib/dedupe.awk` use `key = $1` (order_id) and keep the stderr message. To test, run `sh bin/nightly.sh` on a CSV with the two northwind rows (ORD-76312 1240 and ORD-76315 1290) plus a duplicate ORD-76312 row. Expect northwind billed 2530 cents, with one drop logged.

## Open questions
- No orders CSV for 2026-12-04 exists in the repo. A test input has to be built from the worker.log submit lines (`bin/replay.sh` may help, but I did not read it).
- I did not check whether a resubmission can ever arrive with a different order_id. The logs show that resubmissions keep the same id.

## Where to look first
- `lib/dedupe.awk`: the bug.
- `bin/replay.sh`, `docs/OPERATIONS.md`: may show how to rebuild or replay the input.

## Not examined
- `lib/price.awk`, `lib/invoice.awk`, `lib/validate.sh`, `lib/queue.sh`, `lib/notify.sh`, `config/discounts.csv`, `logs/sync.log`. The evidence above fully explains the missing orders, so I did not need them.
