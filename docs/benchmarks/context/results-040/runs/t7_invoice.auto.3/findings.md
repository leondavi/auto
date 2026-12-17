# Findings

**Summary:** Root cause found. `lib/dedupe.awk` treats an order as a resubmission when its key is customer + day + whole dollars. It does not use order_id, so two different orders from one customer with the same dollar amount on the same day collide, and the second is dropped. The queue timeouts are a red herring: a resubmission has the same order_id, so deduping on `$1` (order_id) is the fix. Leave the queue timeout alone.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars (amount is in cents), with no order_id.
2. Northwind's two small orders hit this key collision:
   - `logs/worker.log:5491`: `2026-12-05T07:16:12Z worker[3] INFO  submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - `logs/worker.log:5505`: `2026-12-05T07:17:40Z worker[1] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   - Both have int(amount/100) = 12. `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
3. Real resubmissions keep the same order_id (for example `logs/worker.log:259` and `:261`, ORD-75063 attempt=1 and attempt=2). Correct drops look like `logs/billing.log:5`: `dedupe: dropped ORD-75004 as resubmission of ORD-75004`.
4. Searching billing.log for drops where the dropped id differs from the original id (`awk '/dedupe: dropped/ && $(NF-4)!=$NF'`) finds 7 wrongly dropped orders: lines 402, 474, 528, 653, 705 and two more. Every one is a different order that was lost.

## Hypotheses
- Fix: in `lib/dedupe.awk`, use `key = $1` (order_id). Test: run `sh bin/nightly.sh` on a CSV that has ORD-76312/ORD-76315 (northwind, 2026-12-04, 1240 and 1290) plus a duplicated row of one of them. Both orders should be billed, and the duplicate should be dropped once. The comment at `lib/dedupe.awk:1-3` should be updated to match.

## Open questions
- Is a resubmission ever sent with a new order_id? The worker log suggests not, since attempts reuse the same id.
- The affected invoices (2026-12-04) need re-running. `bin/replay.sh` was not examined.

## Where to look first
- `lib/dedupe.awk`: the bug is here.
- `bin/nightly.sh:8-12`: the pipeline order is validate, dedupe, price, invoice.

## Not examined
`lib/price.awk`, `lib/invoice.awk`, `lib/validate.sh`, `lib/queue.sh`, `bin/replay.sh`, `docs/`, `logs/sync.log`. The cause was proven without them.
