# Findings

**Summary:** The three complaints have three separate code/config causes, and none of them is the queue timeout. The timeouts only lead to resubmissions that carry the same order id, and order-id dedupe would handle those. Fixes belong in lib/dedupe.awk, config/discounts.csv (or lib/price.awk), and lib/validate.sh.

## Observations
1. **Dedupe key is wrong (northwind and others lose orders).** `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. It keys on customer, day and whole dollars, not on order id. `lib/queue.sh:2` says resubmits use the "(same order id)".
   - logs/billing.log has 5 drops where the ids differ (found with `awk '/dedupe: dropped/ && $6 != $NF' logs/billing.log`):
     - `dedupe: dropped ORD-76315 as resubmission of ORD-76312`. In worker.log these are two different northwind orders: `amount=1240` and `amount=1290`, both day 2026-12-04, so both are 12 dollars.
     - Other false drops: ORD-75728/75166 (fourthcoffee 355225 vs 355245), ORD-76402/75389 (wernham), and ORD-76421/76117 (vandelay; dropped twice because 76421 was also retried).
   - Fix: key on `$1` (order id) only.
2. **Discount case mismatch (umbrella).** `config/discounts.csv:4`: `Umbrella,15`. Orders use `umbrella`. billing.log:802: `price  customer=umbrella orders=40 discount=none`. `lib/price.awk:8` `pct[d[1]] = d[2]` is case-sensitive. Fix: lowercase the CSV entry, and/or apply `tolower()` to both sides in price.awk.
3. **Refunds are rejected.** `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 ...`. Negative amounts (refunds) fail this check. billing.log:2 onward shows many lines like `validate: line 96: bad amount -1300`. Fix: allow an optional minus sign, `/^-?[0-9]+$/`.
   - Also check `lib/invoice.awk:10`. It prints `int(cents/100)` and `cents % 100`, which would format a negative or mixed total wrongly (for example, a negative remainder). It is fine for positive totals.
   - With the current dedupe key, refunds could also collide. Fixing dedupe to use the order id removes that risk.

## Hypotheses
- Queue timeouts are harmless once dedupe uses the order id: every true resubmission I saw keeps the same id (for example ORD-75389 attempt=1/2). Raising QUEUE_TIMEOUT isn't needed. To test, check that all dedupe drops with matching ids are still dropped after the fix.

## Open questions
- I didn't confirm whether invoice.awk handles negative totals correctly in practice. No customer total is likely to go negative overall, but this is unverified.
- No orders CSV is in the repo, so I couldn't run `bin/nightly.sh` end to end. You may need to build a small test CSV.

## Where to look first
- lib/dedupe.awk:6, config/discounts.csv:4 / lib/price.awk:8, lib/validate.sh:8, then lib/invoice.awk:10.

## Not examined
- logs/sync.log, docs/OPERATIONS.md, bin/replay.sh, and lib/notify.sh. These weren't needed to explain the three complaints.
