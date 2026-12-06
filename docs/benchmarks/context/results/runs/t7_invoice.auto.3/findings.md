# Findings: missing orders on 2026-12-04 invoices

**Summary:** Root cause found and confirmed from logs. `lib/dedupe.awk` treats orders as duplicates when they share customer + day + whole-dollar amount, not when they share an order id. So distinct orders with near-equal amounts get dropped. Queue timeouts only cause same-id resubmissions, which are harmless. Fix: key dedupe on the order id (`$1`). Do not touch `QUEUE_TIMEOUT`.

## Observations
1. `lib/dedupe.awk:6` — `  key = $2 "|" $3 "|" int($4 / 100)` — the key is customer|day|amount in dollars. The order id is not in it.
   `lib/dedupe.awk:11` — `  seen[key] = $1`
2. `logs/billing.log` has 7 dedupe drops where the dropped id differs from the kept id. These are all wrongful drops (6 distinct orders):
   - line 402: `dedupe: dropped ORD-75833 as resubmission of ORD-75587` (krusty, 119672 vs 119689 cents)
   - line 474: `ORD-75970` vs `ORD-75631` (fourthcoffee, 268437 vs 268413)
   - line 528: `ORD-76084` vs `ORD-76062` (globex, 373246 vs 373277)
   - line 653: `dedupe: dropped ORD-76315 as resubmission of ORD-76312` (**northwind**, two small orders: 1290 vs 1240 cents, i.e. $12.90 / $12.40). This is the reported case.
   - line 705: `ORD-76432` vs `ORD-76166` (aperture, 130715 vs 130701)
   - lines 733–734: `ORD-76487` vs `ORD-75092` (adventure, 361814 vs 361843). It appears twice because ORD-76487 itself was resubmitted.
   You can verify the amounts with `grep "submit order=ORD-76315" logs/worker.log` (line 5505) and so on. The kept orders are at worker.log lines 5491, 2401, 2586, 4421, 4844, 374.
3. The other ~613 drops are `dropped X as resubmission of X` (same id). These are the real timeout resubmissions, and they are handled correctly. `logs/worker.log` has 629 lines mentioning timeout. Resubmissions reuse the order id (`lib/queue.sh` comment, `docs/OPERATIONS.md:7` "resubmits the order with the same order id").
4. `docs/OPERATIONS.md:11-13` says not to raise the timeout (a 120 s timeout made the 2025 run overrun). Raising it would only hide the problem by making collisions rarer. It would not fix it.

## Fix (where it belongs)
In `lib/dedupe.awk`, change line 6 to `key = $1` (order id). Update the comment and the stderr message to match. The rest of the pipeline is fine: in `bin/nightly.sh`, validate runs, then dedupe, then price, then invoice. Dedupe runs before price, so the raw amounts are identical across resubmissions anyway.
Test it with `sh bin/replay.sh logs/worker.log > /tmp/o.csv && sh bin/nightly.sh /tmp/o.csv`. Northwind's 2026-12-04 count should go up by 1 compared with `logs/billing.log:760` (`orders=36`). Krusty, fourthcoffee, globex, aperture and adventure should each go up by 1. Expect no `dedupe` drops with differing ids.

## Hypotheses
- None outstanding. The cause is proven by the log lines above.

## Open questions
- Can a resubmission ever carry a different amount or day for the same id? The logs show identical fields. If it can, keying on id alone is still correct for "bill once", but which copy is kept (the first) matters.
- billing.log timestamps (05:0x) are earlier than many worker submits (up to 08:19). This looks like clock skew or a log-ordering artifact. Not investigated; it doesn't affect the cause.
- Whether invoices need to be re-issued or mailed (`lib/notify.sh`) for the 6 affected customers is a business decision.

## Where to look first
- `lib/dedupe.awk`: the bug, a one-line fix.
- `bin/nightly.sh`, `bin/replay.sh`: to reproduce and verify.

## Not examined
- `logs/sync.log`, `config/discounts.csv` and `lib/price.awk` in depth. They aren't relevant to the dropped orders.
- No repro script was run (no `repro.sh` exists). The evidence comes from the logs only.
