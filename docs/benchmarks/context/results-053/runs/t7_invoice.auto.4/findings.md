# Findings

**Summary:** The orders go missing because of the dedupe key in `lib/dedupe.awk`, not because of the queue timeouts. The key is customer, day and amount rounded down to whole dollars. It leaves out order_id, so two different orders from the same customer on the same day with the same dollar amount get merged into one. The fix belongs in `lib/dedupe.awk`: key on order_id, which retries keep, as `dropped ORD-75004 as resubmission of ORD-75004` shows.

## Observations
- `lib/dedupe.awk:6` — `  key = $2 "|" $3 "|" int($4 / 100)`. order_id ($1) is not in the key, and the amount is cut to whole dollars.
- `logs/billing.log:653` — `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. These are two separate northwind orders:
  - `logs/worker.log:5491` — `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
  - `logs/worker.log:5505` — `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
  - Both come out as 12 dollars after `int(/100)`, so they collide. These are the "two small orders" in the report.
- The real resubmissions keep the same order_id: `logs/billing.log:5` — `dedupe: dropped ORD-75004 as resubmission of ORD-75004`. Retries also show in the worker log with the same order and amount but `attempt=2` (e.g. `logs/worker.log:261`). So a key of order_id alone removes retries correctly.
- `bin/nightly.sh:8-12` — the pipeline is validate → dedupe → price → invoice → sort.

## Hypotheses
- Changing the key to `$1` (order_id) fixes it. To test: in `logs/billing.log`, count the `dropped X as resubmission of Y` lines where X != Y. Each of those is a wrongly dropped order.
- The timeouts only cause the retries. Raising the queue timeout would not help, and the task says not to.

## Open questions
- I did not run the pipeline. `bin/replay.sh` and `lib/validate.sh` might be able to rebuild an orders CSV from the logs to test with.
- I did not check whether `lib/queue.sh` or `lib/price.awk` also lose or double-count orders.

## Where to look first
- `lib/dedupe.awk`: the fix goes here.
- `bin/replay.sh`: possibly a way to test the fix.

## Not examined
- `lib/price.awk`, `lib/invoice.awk`, `lib/queue.sh`, `lib/validate.sh`, `lib/notify.sh`, `docs/OPERATIONS.md`, `logs/sync.log`, `config/discounts.csv`. I skipped them because the cause was confirmed directly from the logs.
