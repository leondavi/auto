# Findings

**Summary:** Root cause is proven: `lib/dedupe.awk` treats distinct orders as resubmissions. Its key is customer|day|whole dollars and leaves out order_id, so two orders from the same customer on the same day with the same dollar amount collapse into one. The queue timeouts and retries are harmless: retries reuse the same order id. Fix belongs in `lib/dedupe.awk`: key on order_id (`$1`). Do not touch QUEUE_TIMEOUT.

## Observations
1. `lib/dedupe.awk:6` — `  key = $2 "|" $3 "|" int($4 / 100)` — key omits order_id ($1) and truncates cents to dollars.
2. `lib/queue.sh:2` — `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),` — so resubmissions always have the same id; dedupe by `$1` is sufficient and correct.
3. Northwind case: `logs/worker.log:5491` — `2026-12-05T07:16:12Z worker[3] INFO  submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5505` — `2026-12-05T07:17:40Z worker[1] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1` — both key to `northwind|2026-12-04|12`.
4. `logs/billing.log:653` — `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312` — this is the wrongly dropped order.
5. Every drop whose two ids differ (found with awk `$6!=$NF`) is a false drop: billing.log lines 402 (ORD-75833 vs 75587, krusty 119672 vs 119689), 474, 528, 653, 705, 733, 734 (ORD-76487 vs 75092, adventure 361814 vs 361843). Lines 733 and 734 drop ORD-76487 twice: it was itself resubmitted. All other drops have identical ids. These are real retries and are correct.
6. Pipeline: `bin/nightly.sh:9` — `  | awk -f "$here/lib/dedupe.awk" \` — feeds validate → dedupe → price → invoice.

## Hypotheses
- (Proven by logs) Fix: in dedupe.awk, `key = $1` and keep stderr message. Test: run `sh bin/nightly.sh <csv>` on an input with two distinct ids, same customer/day/dollar, plus a duplicate-id line; expect 2 billed, 1 dropped. No repro.sh/orders fixture exists in repo; `bin/replay.sh` may help (not read).

## Open questions
- Can an order id ever be reused on different days? If so, key `$1 "|" $3` would be safer. No evidence of it.

## Where to look first
- `lib/dedupe.awk` (the bug), `bin/replay.sh` (possible way to re-run night), `docs/OPERATIONS.md`.

## Not examined
- `lib/price.awk`, `invoice.awk`, `validate.sh`, `notify.sh`, `logs/sync.log`, `config/discounts.csv`, `bin/replay.sh` — I did not read them. The cause was already proven.
