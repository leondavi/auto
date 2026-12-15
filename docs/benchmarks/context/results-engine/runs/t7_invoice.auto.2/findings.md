# Findings: missing orders on 2026-12-04 invoices

**Summary:** Proven. The cause is the dedupe key in `lib/dedupe.awk`. It is built from customer, day and whole dollars, not from the order id. So two different orders from one customer on one day with the same dollar amount get merged, and one is dropped. Queue timeouts are not the cause: resubmissions keep the same order id (`lib/queue.sh:2`), and the dedupe step already removes them correctly. Fix: dedupe on order id (`$1`). Do not touch QUEUE_TIMEOUT.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars and does not include the order id `$1`.
2. `lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`. A resubmission keeps its order id, so `$1` alone is the right key.
3. Northwind case. `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. The worker log shows these are two separate orders:
   - `logs/worker.log:5505`: `2026-12-05T07:17:40Z worker[1] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   - ORD-76312 was submitted as `customer=northwind day=2026-12-04 amount=1240 attempt=1`. 1240 and 1290 cents both give int(…/100) = 12.
4. `awk '/dedupe: dropped/ && $6 != $10' logs/billing.log` finds 7 drops where the two ids differ. All of them are real orders that were wrongly dropped:
   - 75833 vs 75587 (krusty: 119672 vs 119689)
   - 75970 vs 75631 (fourthcoffee)
   - 76084 vs 76062 (globex)
   - 76315 vs 76312 (northwind)
   - 76432 vs 76166 (aperture)
   - 76487 vs 75092 (adventure: 361814 vs 361843), at `logs/billing.log:733-734`. It appears twice because 76487 was resubmitted. The second line is a correct drop of its own resubmission, but the record kept for that key is ORD-75092.
5. Every other "dropped X as resubmission of X" line (same id on both sides) is a correct drop of a timeout resubmission, e.g. `logs/billing.log:5`.

## Hypotheses
None open. Fix: in `lib/dedupe.awk:6`, use `key = $1`. To check: run `sh bin/nightly.sh <orders.csv>` on a sample that has same-id duplicates plus two different-id orders from one customer and day with the same dollar amount. Each order id should be billed exactly once.

## Open questions
- I did not find a 2026-12-04 orders CSV in the repo to rerun the whole night. `bin/replay.sh` may rebuild one from the logs, but I did not check.
- Could a resubmission ever get a new id, with a different amount? The logs show the same id and the same amount on every attempt.

## Where to look first
- `lib/dedupe.awk`: the one-line fix.
- `bin/nightly.sh`: the pipeline (validate → dedupe → price → invoice).
- `bin/replay.sh`, `docs/OPERATIONS.md`: possibly a way to regenerate the input and rebill.

## Not examined
`lib/price.awk`, `lib/invoice.awk`, `lib/validate.sh`, `lib/notify.sh`, `config/discounts.csv`, `logs/sync.log`, `bin/replay.sh`. The dedupe evidence fully explains the reported symptom.
