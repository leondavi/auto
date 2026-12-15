# Findings

**Summary:** The cause is proven. Orders go missing because `lib/dedupe.awk` treats two orders as duplicates when they have the same customer, day and whole-dollar amount. It should match on order_id. Queue timeouts only create resubmissions that reuse the same order id, and those are harmless. Fix: key dedupe on `$1` (order_id). The queue timeout does not need to change.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer, day and amount in whole dollars. It does not use the order id.
2. Northwind case. `logs/worker.log:5491` `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5505` `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both were submitted once and acked, and both round to 12 dollars. `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`.
3. Every dedupe drop where the dropped id differs from the kept id (found with `awk '/dedupe: dropped/ && $6!=$NF' logs/billing.log`) is a real order that was lost. These are billing.log lines 402, 474, 528, 653, 705, 733 and 734. Lines 733 and 734 both drop ORD-76487 "as resubmission of ORD-75092". That is a genuine resubmission of 76487, but it was dropped against a different order, so 76487 is never billed at all.
4. All other drops have matching ids (for example `logs/billing.log:5` `dedupe: dropped ORD-75004 as resubmission of ORD-75004`). Those are correct resubmission drops.
5. `lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`. This confirms the order id is the right dedupe key.

## Hypotheses
None open. Fix: in `lib/dedupe.awk` set `key = $1`, then update the comment. The input format is `order_id,customer,day,amount_cents` (`lib/dedupe.awk:3`). To test, write a CSV that contains ORD-76312 (amount 1240), ORD-76315 (amount 1290) and a duplicated ORD-75004 line, run `sh bin/nightly.sh file.csv`, and check that northwind is billed for both orders and ORD-75004 is billed once. `bin/replay.sh` may also help.

## Open questions
- I did not check whether `lib/validate.sh` or `lib/price.awk` also drop or merge orders.
- There is no orders CSV in the repo, so I could not run the pipeline from start to finish.

## Where to look first
- `lib/dedupe.awk`: this is the bug.
- `bin/nightly.sh:8-12`: the pipeline order.

## Not examined
`lib/price.awk`, `lib/invoice.awk`, `lib/validate.sh`, `lib/notify.sh`, `logs/sync.log`, `docs/OPERATIONS.md` and `bin/replay.sh`. I skipped them because the dedupe evidence alone explains the reported loss.
