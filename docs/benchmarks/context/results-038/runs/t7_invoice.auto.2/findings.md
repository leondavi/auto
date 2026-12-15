# Findings

**Summary:** The real cause is the dedupe key in `lib/dedupe.awk`. It identifies a "resubmission" by customer + day + whole dollars and ignores order_id. Two different orders from the same customer on the same day with the same dollar amount get merged, so one of them is dropped. Queue timeouts only cause harmless resubmissions with the same order id. The fix belongs in `lib/dedupe.awk`: dedupe on order_id (`$1`). Do not touch `lib/queue.sh`.

## Observations
1. `lib/dedupe.awk:6` — `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars and has no order id.
2. `lib/queue.sh:2-3` — `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`. Resubmissions keep the same id, so `$1` is the correct key.
3. `logs/billing.log:653` — `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. This is the northwind case:
   - `logs/worker.log:5491` — `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - `logs/worker.log:5505` — `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   - Both amounts fall in the same dollar bucket (12), so the second order was dropped.
4. The same bug hit other customers. These billing.log lines drop a *different* id (all other drops have matching ids, which is correct behaviour):
   - 402: ORD-75833 dropped as a resubmission of ORD-75587 (krusty, 119672 vs 119689; worker.log:3474, 2401)
   - 474: ORD-75970 dropped as a resubmission of ORD-75631
   - 528: ORD-76084 dropped as a resubmission of ORD-76062
   - 705: ORD-76432 dropped as a resubmission of ORD-76166
   - 733–734: ORD-76487 dropped as a resubmission of ORD-75092 (adventure, 361814 vs 361843; worker.log:6208, 374)

   I found these with: `awk '/dedupe: dropped/ && $6!=$10' logs/billing.log`
5. `bin/nightly.sh:8-12` is the pipeline: validate → dedupe → price → invoice → sort.

## Hypotheses
- Proven: change the key at dedupe.awk:6 to `key = $1`, which keeps the `seen[key] = $1` logging working. Test by running `sh bin/nightly.sh` on a small CSV with two northwind orders (1240 and 1290, different ids) plus one duplicate row with the same id. Expected result: 2532 billed (before pricing/discounts), with exactly one drop.

## Open questions
- Can a resubmission ever carry a different amount, for example if it was re-priced? In the logs, attempt=2 rows show the same amount, so I assume not.
- I don't know if there is an orders.csv to replay. There isn't one in the repo, and `bin/replay.sh` was not examined.

## Where to look first
- `lib/dedupe.awk`: this is where the fix goes.
- `bin/nightly.sh`: the pipeline, for the repro.

## Not examined
- `lib/price.awk`, `lib/invoice.awk`, `lib/validate.sh`, `lib/notify.sh`, `bin/replay.sh`, `config/discounts.csv`, `docs/OPERATIONS.md` and `logs/sync.log`. The cause was already shown without them, but quickly check invoice.awk/validate.sh for any other per-key collapsing.
