# Findings: missing orders on 2026-12-04 invoices

## Summary
Root cause proven: `lib/dedupe.awk` treats two lines as duplicates when customer, day and amount in whole currency units (`int(amount_cents/100)`) all match. It does not compare the order id. So two different orders from one customer on the same day whose amounts fall in the same 100-cent bucket get merged, and one is never billed. The timeouts and resubmissions are harmless. Fix: dedupe on `order_id` (`$1`) in `lib/dedupe.awk`. Don't touch `QUEUE_TIMEOUT`.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key has no order id. Resubmissions reuse the same order id (`lib/queue.sh:2-3`: "resubmits the order (same order id)"; README: "the same order id can arrive more than once").
2. `logs/billing.log` has 709 "dedupe: dropped" lines. In 7 of them (6 distinct pairs) the dropped id differs from the "original" id, so these are real orders that were lost:
   - `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. This is the northwind case.
   - Also at lines 402 (ORD-75833 vs ORD-75587, krusty), 474 (ORD-75970 vs ORD-75631, fourthcoffee), 528 (ORD-76084 vs ORD-76062, globex), 705 (ORD-76432 vs ORD-76166, aperture), and 733–734 (ORD-76487 vs ORD-75092, adventure; ORD-76487 was also resubmitted).
3. The northwind orders are distinct, small, and each was submitted once (attempt=1) and acked:
   - `logs/worker.log:5491`: `2026-12-05T07:16:12Z worker[3] INFO  submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - `logs/worker.log:5505`: `2026-12-05T07:17:40Z worker[1] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   - int(1240/100) = int(1290/100) = 12, so the keys collide.
4. I recomputed the dedupe key over the attempt=1 submit lines in worker.log. It produces exactly the same 6 collisions as billing.log, so this mechanism accounts for every wrongly dropped order.
5. The timeouts are expected noise. worker.log has 629 lines containing "timeout". `docs/OPERATIONS.md:3-12` says timeouts are "noisy but harmless" and warns against raising the timeout ("in 2025 a 120 s timeout made the night run overrun"). Resubmissions keep their order id, and same-id drops are correct.
6. Data flow: `bin/nightly.sh` runs validate.sh → dedupe.awk → price.awk → invoice.awk → sort. `bin/replay.sh logs/worker.log` rebuilds an orders.csv from the submit lines (it writes to stdout). In my check it found 1500 unique order ids.

## Hypotheses
None open. The cause is shown directly in the logs. Suggested fix: in `lib/dedupe.awk`, set `key = $1` (order id). Keep the stderr message. Optionally update the comment.

How to verify: `sh bin/replay.sh logs/worker.log > orders.csv`, then `sh bin/nightly.sh orders.csv`. After the fix, every "dropped X as resubmission of Y" line should have X == Y, there should be 703 such lines (709 − 6), and northwind's order count should go up by 1, from `orders=36` (`logs/billing.log:760`) to 37. I could not run this because writing temp files and running some pipes was refused. Put the CSV in a scratch location or pipe it.

## Open questions
- Might the same order id arrive with a different amount or day (for example, a corrected resubmission)? The logs show resubmissions with identical fields (`logs/worker.log:259,261`), so deduping on id alone looks safe.
- I didn't check whether `invoice.awk` counts orders or lines, or whether `price.awk` depends on dedupe output in any way beyond the input format.

## Where to look first
- `lib/dedupe.awk`: the bug and the fix (one line).
- `logs/billing.log` lines 402, 474, 528, 653, 705, 733: the wrongly dropped orders.
- `bin/replay.sh` and `bin/nightly.sh`: to reproduce the night.

## Not examined
- I didn't read `lib/validate.sh`, `lib/price.awk`, `lib/invoice.awk`, `lib/notify.sh`, `config/discounts.csv` or `logs/sync.log` closely. The dedupe evidence fully explains the missing orders.
- I didn't run the full pipeline end to end; see Hypotheses for the reason.
