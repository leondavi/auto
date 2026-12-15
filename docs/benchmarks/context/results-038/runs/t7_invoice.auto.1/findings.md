# Findings

**Summary:** The cause is proven. `lib/dedupe.awk` treats two orders as the same if they have the same customer, day and whole-dollar amount (`int(amount/100)`). It never looks at order_id. Different orders with similar amounts get dropped as "resubmissions". The queue timeouts are not the cause: resubmits keep the same order_id. The fix belongs in `lib/dedupe.awk`: dedupe on `$1` (order_id).

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars, with no order_id.
2. Resubmits keep the order_id. Example: `logs/worker.log:259` `... submit order=ORD-75063 customer=northwind day=2026-12-04 amount=26327 attempt=1` and `logs/worker.log:261` `... order=ORD-75063 ... attempt=2`. So order_id is enough to dedupe.
3. Wrong drops in logs/billing.log, where the dropped ID differs from the kept ID. I found them with `awk '/dedupe: dropped/ && $6!=$NF' logs/billing.log`:
   - `dedupe: dropped ORD-76315 as resubmission of ORD-76312`. These are northwind's two small orders: `logs/worker.log:5491` `amount=1240` and `logs/worker.log:5505` `amount=1290`. Both have int(/100)=12.
   - Also: ORD-75833/75587 (krusty, 119672 vs 119689), ORD-75970/75631 (fourthcoffee), ORD-76084/76062 (globex), ORD-76432/76166 (aperture), ORD-76487/75092 (adventure, logged twice because 76487 was resubmitted).
   - That makes 6 distinct orders lost. Every other dropped line has the same ID on both sides, which is a real resubmission.
4. `bin/nightly.sh:8-12`: pipeline is validate.sh -> dedupe.awk -> price.awk -> invoice.awk -> sort.

## Hypotheses
None open. To test: build an orders.csv with northwind 1240 and 1290 on 2026-12-04, plus a duplicate row of one of them, then run `sh bin/nightly.sh file`. Before the fix it bills one order; after the fix it should bill two.

## Open questions
- Does order_id ever change between resubmit attempts? It did not in the samples I checked. Check `lib/queue.sh` to confirm.

## Where to look first
- `lib/dedupe.awk`: change the key to `$1` (keep the stderr message).
- `lib/queue.sh`, `bin/replay.sh`: confirm order_id is preserved on resubmit and replay.

## Not examined
validate.sh, price.awk, invoice.awk, queue.sh, replay.sh, sync.log, docs/OPERATIONS.md, discounts.csv. The billing log evidence was enough to explain the reported symptom.
