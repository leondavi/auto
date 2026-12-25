# Findings

**Summary:** The cause is proven. `lib/dedupe.awk` treats two orders as the same if they have the same customer, day and whole-dollar amount. It should treat them as the same only if they have the same order_id. So two different orders with nearly equal amounts get merged, and the second one is dropped. The queue timeouts only cause retries that resend the same order_id, which the order_id check already handles. Raising the timeout would not help. Fix it in `lib/dedupe.awk`.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer|day|dollars (amount_cents/100, rounded down). It does not include the order_id (`$1`). The input format is `order_id,customer,day,amount_cents` (line 3).
2. `lib/dedupe.awk:1-2` say what dedupe is meant to do: "The queue worker resubmits an order when the queue times out, so one order can arrive two or three times; bill it once." Resubmissions keep the same order_id. For example, ORD-75063 attempt=1 and attempt=2 at `logs/worker.log:259` and `logs/worker.log:261` have the same amount.
3. Northwind case: `logs/billing.log` has `dedupe: dropped ORD-76315 as resubmission of ORD-76312`. In worker.log:
   `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   `submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   These are two different small orders. Both amounts round down to $12, so they get the same key.
4. Every wrong drop in billing.log (dropped id ≠ kept id), found with `awk '/dedupe: dropped/ && $6!=$NF' logs/billing.log`: 75833←75587 (krusty, 119689 vs 119672), 75970←75631, 76084←76062 (globex, 373277 vs 373246), 76315←76312, 76432←76166, 76487←75092 (this line is logged twice). Every other drop line has the same id on both sides, which means it is a real resubmission.
5. `bin/nightly.sh:8-12` is the pipeline: validate.sh → dedupe.awk → price.awk → invoice.awk → sort.

## Fix
Change the key to the order_id: `key = $1`. That keeps one copy of each order_id (resubmissions are dropped) and keeps every distinct order. Nothing needs to change in queue.sh or the timeout.

## Open questions
- I did not check whether a resubmission can ever arrive with a different amount for the same order_id. The samples I looked at always had the same amount. If it can, decide which copy to keep. Keeping the first matches current behaviour.
- I did not check whether the duplicate "dropped ORD-76487" line means 76487 arrived twice or the log line was just repeated. Keying on order_id handles either case.

## Where to look first
- `lib/dedupe.awk`: the bug and the fix.
- `bin/replay.sh`: possibly useful for re-running the pipeline as a test. I did not read it.

## Not examined
I did not read validate.sh, price.awk, invoice.awk, queue.sh, notify.sh, replay.sh, sync.log, docs/ or config/. The dedupe evidence alone fully explains the dropped orders. There is no repro input CSV in the repo, so I ran nothing except awk over the logs.
