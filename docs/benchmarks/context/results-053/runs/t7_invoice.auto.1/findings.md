# Findings

**Summary:** The cause is proven. `lib/dedupe.awk` treats two orders as duplicates when they have the same customer, day and whole-dollar amount, without looking at the order ID. Distinct orders with similar amounts get merged into one. The fix is to key dedupe on order_id (`$1`). Queue timeouts only cause resubmissions, which reuse the same order_id, so the timeout does not need to change.

## Observations
1. `lib/dedupe.awk:6` `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars, and order_id ($1) is not part of it.
2. Resubmissions reuse the same order_id, e.g. `logs/worker.log:259` and `:261`. ORD-75063 is sent with `attempt=1` and then `attempt=2`, same id and same amount=26327. Most dedupe drops have the same id on both sides, e.g. `logs/billing.log:5` `dedupe: dropped ORD-75004 as resubmission of ORD-75004`.
3. Wrong drops, where the two ids differ (found with awk `$6!=$NF` on billing.log). Each pair below has the same customer and day:
   - `logs/billing.log:653` `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. These are northwind's two small orders: `logs/worker.log:5491` amount=1240 and `logs/worker.log:5505` amount=1290. Both are 12 dollars. This is the customer report.
   - `logs/billing.log:402` ORD-75833 dropped as ORD-75587 (krusty: 119672 vs 119689, `worker.log:3474`, `:2401`)
   - `logs/billing.log:733` and `:734` ORD-76487 dropped as ORD-75092 (adventure: 361814 vs 361843). It appears twice because ORD-76487 had a resubmission too.
   - `logs/billing.log:474` ORD-75970 / ORD-75631, `:528` ORD-76084 / ORD-76062, `:705` ORD-76432 / ORD-76166
   - That makes 6 distinct real orders that were lost.
4. `bin/nightly.sh:8-12`: the pipeline is validate → dedupe → price → invoice → sort. `lib/validate.sh` does not drop by amount.

## Hypotheses
None open. Proposed fix: in `lib/dedupe.awk` set `key = $1` and keep the first occurrence. Optionally also update the comment.

To test: run an orders.csv containing ORD-76312 northwind 2026-12-04 1240, ORD-76315 northwind 2026-12-04 1290, and a duplicated ORD-75063 line through `sh bin/nightly.sh`. Expected: northwind gets 3 orders, with ORD-75063 billed once. There is no repro.sh or test data in the repo.

## Open questions
- I could not tell whether a resubmission can ever arrive with a different id or amount. The logs show the same id and amount on every attempt I checked.
- `bin/replay.sh` might be useful to re-bill 2026-12-04. I did not check it.

## Where to look first
- `lib/dedupe.awk`: the bug and where the fix belongs.
- `bin/nightly.sh`: to run the pipeline for testing.

## Not examined
`lib/price.awk`, `lib/invoice.awk`, `lib/queue.sh`, `lib/notify.sh`, `bin/replay.sh`, `docs/OPERATIONS.md`, `logs/sync.log`. The root cause was already proven, so I did not read these.
