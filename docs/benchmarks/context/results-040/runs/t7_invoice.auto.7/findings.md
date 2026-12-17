# Findings: missing orders on 2026-12-04 invoices

**Summary:** Proven. The orders go missing in `lib/dedupe.awk`. The script decides an order is a duplicate by matching customer, day and whole-dollar amount (`int(amount/100)`), not by `order_id`. So when one customer places two different orders on the same day with the same whole-dollar amount, the second order is dropped. The fix belongs in `lib/dedupe.awk`: use `order_id` (`$1`) as the key. The queue timeouts only cause harmless resubmissions of the same order_id, so raising the timeout would not help.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key does not include `$1` (order_id). The header comment, `lib/dedupe.awk:1-2`, says dedupe exists only to drop resubmissions of the *same* order.
2. `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. In worker.log these are two separate northwind orders: `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` (07:16:12Z) and `submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1` (07:17:40Z). Both amounts give int(/100) = 12, so they get the same key. These are the "two small orders" from the report.
3. Running `awk '/dedupe: dropped/ && $6!=$10' logs/billing.log` finds every drop where the two ids differ. There are 7 lines, covering 6 distinct lost orders:
   - billing.log:402 ORD-75833 vs ORD-75587 (krusty, 119672 vs 119689)
   - billing.log:474 ORD-75970 vs ORD-75631 (fourthcoffee, 268437 vs 268413)
   - billing.log:528 ORD-76084 vs ORD-76062 (globex, 373246 vs 373277)
   - billing.log:653 ORD-76315 vs ORD-76312 (northwind)
   - billing.log:705 ORD-76432 vs ORD-76166 (aperture, 130715 vs 130701)
   - billing.log:733-734 ORD-76487 vs ORD-75092 (adventure, 361814 vs 361843). It appears twice because 76487 was resubmitted with attempt=2.
   Every other "dropped" line has the same id on both sides, i.e. a real resubmission, and those drops are correct.
4. `logs/billing.log:760`: `invoice northwind 2026-12-04 orders=36 total=62610.68`. worker.log has 37 distinct northwind attempt=1 submits for that day, so exactly one order is missing.
5. Pipeline: `bin/nightly.sh:9`: `  | awk -f "$here/lib/dedupe.awk" \`, which runs before price.awk and invoice.awk.

## Hypotheses
- Fix: in `lib/dedupe.awk`, change the key to `key = $1` (order_id). Resubmissions keep the same order_id (see the attempt=2/3 lines in worker.log), so this still bills each order exactly once.
- Test: run `sh bin/replay.sh` (it rebuilds the input from worker.log `submit` lines) through the fixed pipeline. Check that northwind gets 37 orders and that the 6 orders above appear on invoices.

## Open questions
- I did not check whether a resubmission can carry a slightly different amount. All the resubmissions I looked at had identical amounts, which supports keying on order_id alone.
- I did not check whether `bin/replay.sh` or `bin/nightly.sh` need arguments. Read them before running.

## Where to look first
- `lib/dedupe.awk`: the bug and the fix.
- `bin/nightly.sh` and `bin/replay.sh`: to reproduce and verify.

## Not examined
- `lib/queue.sh`, `price.awk`, `invoice.awk`, `validate.sh`, `notify.sh`, `logs/sync.log` and `docs/`. The billing.log evidence fully explains the loss, so I did not read them.
