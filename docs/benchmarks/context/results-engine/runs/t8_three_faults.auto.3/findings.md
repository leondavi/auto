# Findings

**Summary:** All three faults are in the billing pipeline, not in the queue. Each has a cause in one line. Raising the queue timeout would fix none of them. Nothing has been changed yet.

## Observations
1. **northwind lost an order: dedupe uses the wrong key.** `lib/dedupe.awk:6` `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer, day and *whole dollars*, not the order id. ORD-76312 (1240 cents, `logs/worker.log:5515`) and ORD-76315 (1290 cents, `logs/worker.log:5527`) both come out as 12 dollars. `logs/billing.log:685` `dedupe: dropped ORD-76315 as resubmission of ORD-76312`. A real resubmission keeps the same order id (for example ORD-75004 attempt=1 and attempt=2, `logs/worker.log:12,14`), so the key should be the order id, `$1`.
2. **umbrella got no discount: the name's case doesn't match.** `config/discounts.csv:4` `Umbrella,15`, but orders use `customer=umbrella`. `lib/price.awk:12` `  if ($2 in pct) ...` is an exact, case-sensitive lookup. Fix: compare names in lowercase in price.awk (`pct[tolower(d[1])]` and `tolower($2) in pct`), or fix the CSV, or both. The CSV comes "from the CRM export", so a fix in code is safer against the next export.
3. **Refunds are rejected as invalid.** `lib/validate.sh:8` `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }` rejects negative amounts. Refunds are negative (`logs/worker.log:287` `refund order=RFD-0001 customer=umbrella day=2026-12-04 amount=-1300 for=ORD-75072`). `logs/billing.log:2` onward shows `validate: ... bad amount -1300`, `-2575`, and so on. Fix: allow `^-?[0-9]+$`. Then check what happens next: invoice.awk:10 prints with `int(cents/100)` and `cents % 100`. If a customer's net total is negative, that output is wrong, and negative totals that aren't whole dollars also print badly. Refunds also count toward `orders=n`, which may not be wanted.

## Hypotheses
- The queue timeouts only cause resubmissions with the *same* order id. That is harmless once dedupe keys on `$1`, so the timeout isn't the cause. Test: run `sh bin/nightly.sh <orders.csv>` on input that has two different orders with the same dollar amount, a duplicate id, a refund line, and an umbrella order.

## Open questions
- No orders.csv in the repo; the next agent should build a small one to test with. bin/replay.sh may help (not read).
- Should a refund count in `orders=`? Should invoice.awk handle negative totals (fix the sign when formatting)?

## Where to look first
lib/dedupe.awk:6, config/discounts.csv:4 / lib/price.awk:8,12, lib/validate.sh:8, lib/invoice.awk:10.

## Not examined
lib/queue.sh, lib/notify.sh, bin/replay.sh, logs/sync.log, docs/OPERATIONS.md (the cause was already clear without them).
