# Findings: missing orders on 2026-12-04 invoices

**Summary:** Cause found. `lib/dedupe.awk` decides two rows are duplicates by looking at customer + day + amount in whole dollars, and it ignores order_id. So two separate orders from the same customer on the same day with the same dollar amount get merged into one, and the second is never billed. Queue timeouts are not the cause: resubmits keep the same order_id. The fix is to make `order_id` (`$1`) the dedupe key. Do not raise the timeout.

## Observations
1. `lib/dedupe.awk:6` — `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars. order_id is not part of it.
2. Resubmits reuse the same order id. For example, `logs/worker.log:6209` — `2026-12-05T08:20:14Z worker[4] WARN  queue  timeout after 30s order=ORD-76487, resubmitting (attempt 2/3)`, and the next line, 6210, submits `order=ORD-76487 ... attempt=2`.
3. Most drops have the same id on both sides, which means they were real resubmits, e.g. `logs/billing.log:5` — `2026-12-05T05:00:03Z billing INFO  dedupe: dropped ORD-75004 as resubmission of ORD-75004`.
4. Seven drops have different ids, which means real orders were lost. I found them with `awk '/dropped/ && $6 != $NF' logs/billing.log`:
   - `logs/billing.log:402` — `2026-12-05T05:02:57Z billing INFO  dedupe: dropped ORD-75833 as resubmission of ORD-75587`
   - lines 474, 528, 653, 705, 733, 734 (75970/75631, 76084/76062, 76315/76312, 76432/76166, and 76487/75092 twice).
5. These are separate orders that happen to share a dollar amount: `logs/worker.log:2401` `submit order=ORD-75587 customer=krusty day=2026-12-04 amount=119689 attempt=1` and `logs/worker.log:3474` `submit order=ORD-75833 customer=krusty day=2026-12-04 amount=119672 attempt=1`. Both are 1196 dollars.
6. Totals: `logs/billing.log:737` — `2026-12-05T05:05:21Z billing INFO  dedupe done kept=1494 dropped=620`. That is 620 drops. About 613 are real resubmits (the "600+ timeouts") and 7 are wrongly dropped orders.
7. Pipeline order, from `bin/nightly.sh:8-12`: validate.sh, then dedupe.awk, then price.awk, then invoice.awk, then sort.

## Hypotheses
- Fix: in `lib/dedupe.awk:6`, use `key = $1`. Resubmits keep their id, so they are still dropped, and distinct orders are kept. One thing to check: whether a resubmit can ever arrive with a different amount. In the logs, attempts reuse the same amount (e.g. worker.log:6208/6210, both 361814).
- How to test: build an orders.csv with two orders from the same customer and day, different ids and close amounts (e.g. 1250 and 1299), plus one id repeated. Run `sh bin/nightly.sh file.csv`. Both distinct orders should be billed and the repeat dropped once. `bin/replay.sh` may help with this; I did not read it.

## Open questions
- "northwind" does not appear in any log I searched, so I could not tie the 7 lost orders to that customer. It is probably the same mechanism ("two small orders" with the same dollar amount).
- I did not check whether any other place deduplicates or aggregates rows.

## Where to look first
- `lib/dedupe.awk`: the bug is here, and the fix is one line.
- `bin/replay.sh`: may be the way to re-run last night's orders.

## Not examined
I did not read price.awk, invoice.awk, queue.sh, notify.sh, replay.sh, docs/OPERATIONS.md, config/discounts.csv or logs/sync.log, because the dedupe evidence already explains every lost order.
