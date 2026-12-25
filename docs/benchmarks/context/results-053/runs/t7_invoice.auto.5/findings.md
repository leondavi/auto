# Findings

**Summary:** The root cause is proven. `lib/dedupe.awk` builds its key from customer, day and whole dollars of the amount, not from order_id. So two different orders from one customer on one day whose amounts fall in the same dollar get merged, and one is dropped. The queue timeouts only cause harmless resubmissions with the same order_id. Fix dedupe.awk to key on order_id (`$1`). Do not touch the queue timeout.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars and leaves out `$1` (order_id).
2. `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. These are two different orders.
3. `logs/worker.log:5491`: `2026-12-05T07:16:12Z worker[3] INFO  submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   `logs/worker.log:5505`: `2026-12-05T07:17:40Z worker[1] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   Both amounts give int(amount/100) = 12, so the keys collide. These are northwind's "two small orders".
4. Real resubmissions look like `logs/worker.log:259/261`, where ORD-75063 is sent again with attempt=2 and the same order_id and amount. In billing.log almost every drop says "dropped X as resubmission of X", i.e. the same ID (`logs/billing.log:5`: `dedupe: dropped ORD-75004 as resubmission of ORD-75004`). Those drops are correct.
5. `lib/dedupe.awk:1-2` (comment): resubmissions happen on queue timeout, so "one order can arrive two or three times". Timeouts cause duplicates, not losses.

## Hypotheses
- Fix: `key = $1` (order_id), or `$1` plus the other fields if you want to be careful. Keep the stderr message and the pass-through. Test: build a small CSV with ORD-76312/76315 (northwind, 2026-12-04, 1240/1290) and a repeated ORD-75063 row, then run `sh bin/nightly.sh file.csv`. Both northwind orders should be billed, and ORD-75063 once.
- Other mismatched drops ("X as resubmission of Y", X≠Y) probably exist for other customers. Find them with an awk script file, or grep with no backreference. My inline awk attempt broke on shell quoting.

## Open questions
- I did not check whether a resubmitted order can arrive with a different amount (for example, re-priced). If it can, an order_id-only key is still the right choice.
- I did not check whether validate.sh, price.awk or invoice.awk also drop or merge rows.

## Where to look first
- `lib/dedupe.awk` (the fix goes here).
- `bin/nightly.sh` for the pipeline order: validate → dedupe → price → invoice → sort.

## Not examined
lib/queue.sh, lib/validate.sh, price.awk, invoice.awk, notify.sh, bin/replay.sh, docs/OPERATIONS.md, sync.log. The cause was already shown directly, so I didn't need them.
