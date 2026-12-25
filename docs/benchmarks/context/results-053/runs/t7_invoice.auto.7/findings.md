# Findings: missing orders on 2026-12-04 invoices

**Summary:** The cause is proven from the logs. `lib/dedupe.awk` treats two orders as the same resubmission when they share customer, day and whole-dollar amount. It does not compare order ids. Different orders that round to the same dollar amount get dropped. The fix belongs in `lib/dedupe.awk`: key on the order id (`$1`). The queue timeout is not the cause and should stay as it is.

## Observations
1. `lib/dedupe.awk:6` — `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars, with no order id.
2. `lib/queue.sh:2` — `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`. Resubmissions keep the same order id, so the order id alone is the right dedupe key.
3. Northwind case. In `logs/worker.log`, ORD-76312 was submitted with `amount=1240` and ORD-76315 with `amount=1290`. Both are northwind, day 2026-12-04, and both give int(/100)=12. Result: `logs/billing.log:653` — `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
4. All the cases where dedupe dropped an order under a *different* id (billing.log lines 402, 474, 528, 653, 705, 733, 734):
   - `dropped ORD-75833 as resubmission of ORD-75587` (krusty, 119672 vs 119689 cents)
   - `dropped ORD-75970 as resubmission of ORD-75631`
   - `dropped ORD-76084 as resubmission of ORD-76062`
   - `dropped ORD-76315 as resubmission of ORD-76312` (northwind)
   - `dropped ORD-76432 as resubmission of ORD-76166`
   - `dropped ORD-76487 as resubmission of ORD-75092` (adventure, 361814 vs 361843). This line appears twice (733 and 734), so ORD-76487 itself was resubmitted too.
   
   Every other dropped line is `ORD-X as resubmission of ORD-X`, which is correct behaviour.
5. `bin/nightly.sh:8-12`: the pipeline is validate.sh | dedupe.awk | price.awk | invoice.awk | sort.

## Hypotheses
- Fix: in `lib/dedupe.awk`, set `key = $1`. Optionally make it `$1` plus the other fields, but the order id must be part of the key. You could test this by feeding a CSV with ORD-1,northwind,2026-12-04,1240 / ORD-2,northwind,2026-12-04,1290 / ORD-1,northwind,2026-12-04,1240 to `sh bin/nightly.sh`. The expected result is 2 orders billed and 2520 cents before discount. I did not run this.

## Open questions
- I did not check whether a resubmission can ever carry a different amount for the same id. The worker log samples show identical amounts.
- I did not read `bin/replay.sh`. It could be used to regenerate invoices for 2026-12-04.

## Where to look first
- `lib/dedupe.awk`: the bug and the fix.
- `bin/replay.sh` and `docs/OPERATIONS.md`: for re-running the affected night.

## Not examined
price.awk, invoice.awk, notify.sh, validate.sh (skimmed, fine), config/discounts.csv, sync.log. None of these is needed to explain the dropped orders.
