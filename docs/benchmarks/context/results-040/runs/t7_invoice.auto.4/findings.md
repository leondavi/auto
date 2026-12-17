# Findings: missing orders on 2026-12-04 invoices

**Summary:** The cause is the dedupe step, not the queue timeout. `lib/dedupe.awk` treats two orders as duplicates when they have the same customer, the same day and the same whole-dollar amount. It should match on order id. Distinct orders were dropped. The fix belongs in `lib/dedupe.awk:6`.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars. It does not use the order id ($1).
2. `lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`. A resubmission keeps its order id, so the id alone identifies duplicates.
3. Northwind's two small orders, both acked once and never retried:
   - `logs/worker.log:5491`: `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - `logs/worker.log:5505`: `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   - `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. Both amounts give int(amount/100) = 12, so the keys collide.
4. `logs/billing.log` has 620 "dedupe: dropped" lines. 613 of them drop a true resubmission (same id), which is correct. 7 drop an order with a different id, which is wrong: lines 402, 474, 528, 653, 705, 733 and 734. Lines 733 and 734 are both `dropped ORD-76487 as resubmission of ORD-75092`. Command used: `awk '/dedupe: dropped/ && $6!=$10' logs/billing.log`.
5. The 600+ timeouts produce the legitimate resubmissions, and dedupe handles them. Raising QUEUE_TIMEOUT would not stop the wrong collisions.

## Hypotheses
- Fix: in `lib/dedupe.awk`, set the key to the order id (`key = $1`). Keep the first occurrence. Test it by running `sh bin/nightly.sh <orders.csv>` on a fixture containing ORD-76312 (1240) and ORD-76315 (1290) for northwind, plus a repeated id. Expected result: 2 distinct orders billed and the repeated one billed once.

## Open questions
- ORD-76487 is dropped twice "as resubmission of ORD-75092". ORD-76487 was probably submitted twice and was itself a true resubmission. Keying by id still bills it once.
- I found no orders.csv for 2026-12-04 in the repo, so I could not re-run the pipeline. `bin/replay.sh` may be able to replay a night's orders. I did not read it.

## Where to look first
- `lib/dedupe.awk`: the bug and the place to fix it.
- `bin/nightly.sh:8-12`: the pipeline order (validate → dedupe → price → invoice).

## Not examined
- `lib/validate.sh`, `price.awk`, `invoice.awk`, `notify.sh`, `bin/replay.sh`, `logs/sync.log`, `docs/OPERATIONS.md`. The evidence above fully explains the reported symptom.
