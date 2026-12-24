# Findings

**Summary:** Root cause is the dedupe key in `lib/dedupe.awk`: it treats orders as duplicates when customer, day and whole-dollar amount match, ignoring order_id. So two different orders from the same customer on the same day with the same dollar amount get merged into one. Queue timeouts/resubmissions are expected and are handled fine when the key is order_id. The fix belongs in `lib/dedupe.awk` (key on `$1`). Leave the queue timeout alone.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key uses customer|day|dollars and leaves out order_id (`$1`). The comment at `lib/dedupe.awk:1-2` says the goal is to drop *resubmissions of one order*, and a resubmission keeps its order_id (see worker.log attempt=2 lines).
2. Drops where the IDs differ (wrong merges), found with `awk '/dropped/ && $6!=$NF' logs/billing.log`:
   - `logs/billing.log:402`: `2026-12-05T05:02:57Z billing INFO  dedupe: dropped ORD-75833 as resubmission of ORD-75587`
   - `logs/billing.log:474`: `... dropped ORD-75970 as resubmission of ORD-75631`
   - `logs/billing.log:528`: `... dropped ORD-76084 as resubmission of ORD-76062`
   - `logs/billing.log:653`: `... dropped ORD-76315 as resubmission of ORD-76312`
   - `logs/billing.log:705`: `... dropped ORD-76432 as resubmission of ORD-76166`
   - `logs/billing.log:733`: `... dropped ORD-76487 as resubmission of ORD-75092` (logged twice, because 76487 was also resubmitted once)
   All the other drops have the same ID on both sides, so they are real resubmissions.
3. Example of a wrong merge: `logs/worker.log:2401` `submit order=ORD-75587 customer=krusty day=2026-12-04 amount=119689 attempt=1` and `logs/worker.log:3474` `submit order=ORD-75833 customer=krusty day=2026-12-04 amount=119672 attempt=1`. These are different orders and both were acked. Both amounts are $1196.xx, so the key collided.
4. `logs/billing.log:737`: `dedupe done kept=1494 dropped=620`. About 620 drops line up with the roughly 600 timeouts, so resubmission is the normal case, not the bug.
5. `bin/nightly.sh:9`: `  | awk -f "$here/lib/dedupe.awk" \`. This is the only place dedupe runs (validate, then dedupe, then price, then invoice).

## Hypotheses
- Fix: in `lib/dedupe.awk`, set `key = $1` (order_id). Resubmissions of one order will still be dropped, and distinct orders will all be billed. To test, run a CSV with two orders that share customer, day and dollar amount but have different IDs, plus one duplicated ID, through `sh bin/nightly.sh file.csv`. Expect two billed orders plus one.
- Northwind: I didn't find the specific colliding pair in billing.log. The grep for the 6054-cent order found only ORD-75554. The mechanism is the same, but the northwind pair may be in input that isn't fully logged. Not critical.

## Open questions
- Can a resubmitted line carry a slightly different amount? The worker log suggests not (attempt 2 repeats the amount exactly). If it never does, keying on order_id alone is safe.
- I didn't confirm whether `bin/replay.sh` or a test/repro script exists to check the fix against.

## Where to look first
- `lib/dedupe.awk`: the one-line fix.
- `bin/nightly.sh`: pipeline, for an end-to-end check.

## Not examined
- `lib/price.awk`, `lib/invoice.awk`, `lib/validate.sh`, `lib/queue.sh`, `lib/notify.sh`, `config/discounts.csv`, `logs/sync.log`. The evidence points squarely at dedupe, so I didn't read these.
