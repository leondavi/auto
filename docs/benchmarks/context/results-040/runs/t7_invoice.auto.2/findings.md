# Findings: missing orders on the 2026-12-04 invoices

**Summary:** The cause is the dedupe key in `lib/dedupe.awk`. It treats two different orders as the same order when they share customer, day and whole-dollar amount, and drops the second one. Queue timeouts and resubmissions only produce duplicates with the *same* order id, so they are harmless. Fix: dedupe on order id (`$1`). Do not change the queue timeout.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|amount in dollars. It does not include the order id.
2. `lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`. A resubmission always has the same order id, so keying on `$1` is enough to catch them.
3. Northwind case: `logs/worker.log:5491` `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5505` `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. These are two separate orders that were both acked (lines 5492 and 5506). 1240/100 and 1290/100 both give 12, so the keys collide.
   `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
4. All the wrong drops, where the dropped id differs from the original, found with `awk '/dedupe: dropped/ && $6!=$10' logs/billing.log`, are at billing.log lines 402, 474, 528, 653, 705, 733 and 734:
   - `dedupe: dropped ORD-75833 as resubmission of ORD-75587`
   - `dedupe: dropped ORD-75970 as resubmission of ORD-75631`
   - `dedupe: dropped ORD-76084 as resubmission of ORD-76062`
   - `dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   - `dedupe: dropped ORD-76432 as resubmission of ORD-76166`
   - `dedupe: dropped ORD-76487 as resubmission of ORD-75092` (twice; ORD-76487 was resubmitted)

   Every other drop has the form `dropped X as resubmission of X`, and those are correct, e.g. `logs/billing.log:5`.
5. `bin/nightly.sh:8-12`: the pipeline is validate → dedupe → price → invoice → sort.

## Hypotheses
- Proposed fix (confirmed for the northwind case by reading the code and logs, but not run): in `lib/dedupe.awk`, set `key = $1`. Resubmissions have the same id, so each order is billed exactly once, and orders with similar amounts are no longer merged.
- To test: build a small orders.csv with two northwind orders of 1240 and 1290 on 2026-12-04, plus one order repeated three times, then run `sh bin/nightly.sh file.csv`. Expect 3 orders billed.

## Open questions
- Whether `validate.sh`, `price.awk` or `invoice.awk` also lose or duplicate orders. I did not read them.
- I did not check the `repro.sh` or `bin/replay.sh` tooling. There may be a test harness there.

## Where to look first
- `lib/dedupe.awk`: the fix (a one-line change to the key).
- `bin/replay.sh`: may be useful for replaying the night's orders to check the fix.

## Not examined
- `lib/validate.sh`, `lib/price.awk`, `lib/invoice.awk`, `lib/notify.sh`, `config/discounts.csv`, `docs/OPERATIONS.md` and `logs/sync.log`. I skipped them because the cause was clearly in `dedupe.awk`.
