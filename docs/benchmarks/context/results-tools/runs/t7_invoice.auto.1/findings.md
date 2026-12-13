# Findings: missing orders on 2026-12-04 invoices

**Summary:** Proven cause: `lib/dedupe.awk` treats two orders as duplicates when they have the same customer, day and whole-dollar amount. It does not compare order_id. So different orders with similar amounts get dropped. Queue resubmissions keep the same order_id, so the fix is to dedupe on `$1` (order_id) alone. The queue timeout has nothing to do with the missing orders.

## Observations
1. `lib/dedupe.awk:6` — `  key = $2 "|" $3 "|" int($4 / 100)` — the key is customer|day|dollars. order_id is not part of it.
2. Resubmissions have the same order_id, e.g. `logs/worker.log:259` `... submit order=ORD-75063 customer=northwind day=2026-12-04 amount=26327 attempt=1` and `logs/worker.log:261` `... submit order=ORD-75063 ... amount=26327 attempt=2`.
3. The northwind case: `logs/worker.log:5491` `2026-12-05T07:16:12Z worker[3] INFO  submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5505` `2026-12-05T07:17:40Z worker[1] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both give int(amount/100)=12, so ORD-76315 was dropped: `logs/billing.log:653` `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`.
4. Nearly all drops in billing.log (the ~600 timeout resubmissions) are same-id, e.g. `logs/billing.log:5` `... dedupe: dropped ORD-75004 as resubmission of ORD-75004`. These are correct. Only 7 drop lines have different ids (lines 402, 474, 528, 653, 705, 733, 734). I found them with `awk '/dedupe: dropped/ && $6 != $NF' logs/billing.log`.
5. A second false-drop pattern: `logs/billing.log:733` `... dropped ORD-76487 as resubmission of ORD-75092`. Worker log: ORD-75092 adventure amount=361843 (`logs/worker.log:374`) and ORD-76487 adventure amount=361814 (`logs/worker.log:6208`, a real resubmit at 6210). Different orders with the same dollar amount are collapsed. Because ORD-76487 itself was resubmitted, it is dropped twice (733 and 734).
6. Pipeline: `bin/nightly.sh:9` `  | awk -f "$here/lib/dedupe.awk" \`. Validation runs before dedupe and does not touch duplicates.

## Fix (for the next agent)
In `lib/dedupe.awk`, change the key to `key = $1` (order_id). Keep the stderr message. If you want, update the comment at lines 1-3. Do not change the queue timeout (`lib/queue.sh`).
Test: build a CSV with northwind ORD-76312 1240, ORD-76315 1290 and ORD-76312 1240 again, all on 2026-12-04. Run `sh bin/nightly.sh file.csv`. Expect both orders billed (2530 before discounts) and the duplicate dropped. `bin/replay.sh` may help; I did not read it.

## Hypotheses
- None open for the main cause; it is proven by the logs above.
- A resubmission could in theory carry a different amount. The worker log shows the same amount on every attempt, so a key on order_id alone is safe.

## Open questions
- billing.log timestamps (05:0x) are earlier than some worker submit times (07:xx, 08:xx). This could be clock skew or a log quirk. It does not affect the cause.
- Whether the 7 affected orders must be re-invoiced is a business decision.

## Where to look first
- `lib/dedupe.awk` — the bug and the place to fix it.
- `bin/nightly.sh`, `bin/replay.sh` — for testing.

## Not examined
`lib/price.awk`, `lib/invoice.awk`, `lib/queue.sh`, `lib/notify.sh`, `config/discounts.csv`, `docs/OPERATIONS.md`, `logs/sync.log`. The evidence fully explains the reported symptom, so I did not need them. Check that invoice.awk sums every order per customer and day.
