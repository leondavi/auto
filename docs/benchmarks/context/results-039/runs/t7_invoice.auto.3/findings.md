# Findings

**Summary:** Orders go missing because `lib/dedupe.awk` builds its key from customer, day and whole-dollar amount, not from the order id. So two different orders from the same customer on the same day, with the same dollar amount, count as duplicates and the second is dropped. The queue timeouts only cause resubmissions that have the same order id, so they are not the cause. The fix belongs in `lib/dedupe.awk`: key on `$1` (order_id).

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars, and the order id is not in it.
2. `lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`. Resubmissions keep the same id, so keying on the id is enough to drop them.
3. The northwind case: `logs/worker.log:5491` `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5505` `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both amounts round down to 12 dollars, so the key is the same.
4. `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. This shows a real order being dropped.
5. Over all of `logs/billing.log`, 7 dedupe drops have a different id from the order they were matched to (found with `awk '/dedupe: dropped/ && $6!=$NF'`). Examples: line 402 (`dropped ORD-75833 as resubmission of ORD-75587`), lines 474, 528, 653 and 705. All the other drops have the same id on both sides (for example line 5, `dropped ORD-75004 as resubmission of ORD-75004`); those are real resubmissions and dropping them is correct.

## Hypotheses
- The fix is to change line 6 to `key = $1`. Test it by running `sh bin/nightly.sh` on a CSV that has the ORD-76312 and ORD-76315 rows plus a duplicate ORD-76312 row. You should get northwind billed for 2 orders. No orders CSV is in the repo, so build one from the worker.log `submit` lines.

## Open questions
- `bin/replay.sh`, `lib/validate.sh`, `lib/price.awk` and `lib/invoice.awk` were not read. Something in them might also matter, for example whether validate passes `order_id` in `$1`.
- Billing ran at about 05:00, but some worker submits are later (up to about 08:16). This may be a separate timing issue, or the logs may just be ordered that way. I did not check it.

## Where to look first
- `lib/dedupe.awk`: the bug is here.
- `bin/nightly.sh`: the pipeline order is validate → dedupe → price → invoice.

## Not examined
- `docs/OPERATIONS.md`, `config/discounts.csv`, `lib/notify.sh` and `logs/sync.log`. They don't seem relevant to the drops.
- Raising `QUEUE_TIMEOUT` in `lib/queue.sh` is not needed. Don't do it.
