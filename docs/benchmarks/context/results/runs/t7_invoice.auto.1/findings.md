# Findings: missing orders on 2026-12-04 invoices

**Summary:** The cause is proven: `lib/dedupe.awk` keys on customer + day + whole dollars (`int(amount/100)`), not on order id. Two different orders from the same customer on the same day with the same dollar amount get merged, and one of them is dropped. The queue timeouts are a side issue. Each resubmission reuses its order id, so the fix belongs in `lib/dedupe.awk`: key on `$1` (order_id). Don't touch `QUEUE_TIMEOUT`.

## Observations
1. `lib/dedupe.awk:5` — `  key = $2 "|" $3 "|" int($4 / 100)` builds the key from customer|day|dollars. Its header comment says resubmissions reuse the same id: `lib/queue.sh:2-3` "resubmits the order (same order id)".
2. Northwind case. Two different orders with the same dollar amount (12):
   - `logs/worker.log:5491` — `2026-12-05T07:16:12Z worker[3] INFO  submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - `logs/worker.log:5505` — `2026-12-05T07:17:40Z worker[1] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   - `logs/billing.log:653` — `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
3. Of 620 "dedupe: dropped" lines in billing.log, 613 are real resubmissions (same id) and 7 are wrong drops (different ids), at billing.log lines 402, 474, 528, 653, 705, 733, 734. Example: `logs/billing.log:402` — `... dedupe: dropped ORD-75833 as resubmission of ORD-75587` (krusty, 119689 vs 119672 cents, `logs/worker.log:2401`, `:3474`). Lines 733 and 734 both drop ORD-76487 (attempts 1 and 2, `logs/worker.log:6208`, `:6210`) "as resubmission of ORD-75092" (adventure, 361843 vs 361814). So ORD-76487 is never billed. With an id-based key, one copy would be kept.
4. The timeouts are expected behaviour, per `docs/OPERATIONS.md:8-9`: "they are noisy but harmless, because the pipeline drops resubmissions (lib/dedupe.awk)". The same doc, at lines 11-12, warns against raising the timeout. worker.log has 629 lines matching "timeout".
5. The pipeline order is in `bin/nightly.sh`: validate → dedupe → price (discounts) → invoice → sort. Dedupe runs on the raw cents amount, before discounts.

## Fix (where it belongs)
In `lib/dedupe.awk`, change the key to `key = $1` (order id), and update the comment. Leave `lib/queue.sh` unchanged.

Possible test: `sh bin/replay.sh logs/worker.log > /tmp/orders.csv; sh bin/nightly.sh /tmp/orders.csv`. Then check that northwind's invoice includes both ORD-76312 and ORD-76315, and that no "dropped X as resubmission of Y" line has X≠Y. replay.sh emits every submit attempt, so it reproduces the duplicates.

## Hypotheses
None open. The cause is shown directly in the logs.

## Open questions
- Could a resubmission ever arrive with a different id or amount? The logs show the same id and the same amount every time. I did not check this exhaustively.
- `logs/billing.log:760` reports northwind at orders=36. I did not recompute that total.
- There is no repro.sh in the repo, although one is mentioned in the allowed commands.

## Where to look first
- `lib/dedupe.awk`: the bug.
- `bin/nightly.sh`, `bin/replay.sh`: for verifying the fix.

## Not examined
`logs/sync.log`, `lib/notify.sh`, `lib/price.awk` details, `lib/validate.sh` details. They are not involved in the drop path.
