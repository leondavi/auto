# Findings

**Summary:** Root cause found. The resubmission dedupe in `lib/dedupe.awk` builds its key from customer, day and whole-dollar amount, not from the order id. So two different orders from the same customer on the same day with the same dollar amount get merged, and one of them is dropped. Queue timeouts only cause resubmissions, and those reuse the same order id. Raising the timeout would not fix this. The fix belongs in `lib/dedupe.awk`: key on the order id (`$1`).

## Observations
1. `lib/dedupe.awk:6` — `  key = $2 "|" $3 "|" int($4 / 100)`. The key has no order id, and `int($4/100)` turns cents into whole dollars.
2. `lib/queue.sh:2` — `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`. A resubmission keeps its id, so keying on `$1` is enough.
3. Northwind case: `logs/worker.log:5491` `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5505` `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both amounts give int(12.40) = int(12.90) = 12.
4. `logs/billing.log:653` — `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
5. In billing.log, only 7 drop lines have a dropped id different from the original id (`awk '/dedupe: dropped/ && $6 != $10' logs/billing.log`), at lines 402, 474, 528, 653, 705, 733 and 734. For example, line 733: `dedupe: dropped ORD-76487 as resubmission of ORD-75092`. These are the wrongly dropped orders: 6 distinct orders, because ORD-76487 appears twice. Every other drop is a real resubmission with the same id.

## Hypotheses
- Fix: in `lib/dedupe.awk`, set `key = $1`, and keep the first occurrence of each id. To test, run `sh bin/nightly.sh <orders.csv>` on a CSV containing ORD-76312 and ORD-76315 (same customer and day, amounts 1240 and 1290), plus a duplicate line for one id. Expect both orders billed and the duplicate dropped once. There is no orders CSV in the repo, so build a small test input.

## Open questions
- Does any resubmission arrive with a changed amount or id? Not checked in full; queue.sh says the id stays the same.

## Where to look first
- `lib/dedupe.awk` (the bug), `bin/nightly.sh` (pipeline order).

## Not examined
- `lib/validate.sh`, `price.awk`, `invoice.awk`, `bin/replay.sh`, `sync.log`, `docs/`. The root cause was already explained by the evidence above.
