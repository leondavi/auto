# Findings

**Summary:** All three complaints come from bugs in the pipeline code and config. None comes from the queue timeout. The 600+ timeouts cause resubmissions that reuse the same order id (`lib/queue.sh:2`), and dedupe drops those correctly. Raising the timeout would fix nothing. Three separate fixes are needed: `lib/dedupe.awk`, `config/discounts.csv` (or `lib/price.awk`) and `lib/validate.sh`.

## Observations

1. **Dedupe key is wrong. This is the northwind bug.** `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer+day+whole dollars, so two *different* orders from the same customer on the same day with the same dollar amount get merged into one. But resubmissions keep the same order id (`lib/queue.sh:2-3`: "resubmits the order (same order id)"). The key should be `$1` (order_id).
   - Evidence: almost every dedupe line has dropped id == original id, e.g. `logs/billing.log:54`: `dedupe: dropped ORD-75004 as resubmission of ORD-75004`. Five lines have *different* ids, and those are distinct orders that were wrongly dropped:
     - `logs/billing.log:402`: `dedupe: dropped ORD-75728 as resubmission of ORD-75166`
     - `logs/billing.log:685`: `dedupe: dropped ORD-76315 as resubmission of ORD-76312`
     - `logs/billing.log:714`: `dedupe: dropped ORD-76402 as resubmission of ORD-75389`
     - `logs/billing.log:725` and `:726`: `dedupe: dropped ORD-76421 as resubmission of ORD-76117` (726 is a legitimate same-id retry of 76421 being dropped again against the bad key)
   - I did not check which of these is northwind's (the billing log has no customer on these lines). worker.log or sync.log may show it.
2. **Discount is case-sensitive, so umbrella got none.** `config/discounts.csv:4`: `Umbrella,15`. Orders use lowercase `umbrella`, and `lib/price.awk:12`: `  if ($2 in pct) $4 = ...` is an exact match. Log: `logs/billing.log:802`: `billing DEBUG price  customer=umbrella orders=40 discount=none`. Fix: lower-case the keys in price.awk (`pct[tolower(d[1])]`, and look up `tolower($2)`) and/or fix the CSV. Fixing price.awk also protects against future CRM exports with capitals.
3. **Refunds (negative amounts) are rejected by validation.** `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`. Log: `logs/billing.log:2`: `billing WARN  validate: line 96: bad amount -1300`, and many more like it (lines 2 to about 50). Fix: allow an optional leading minus, `/^-?[0-9]+$/`.
   - Knock-on effects to check after the fix:
     - `lib/invoice.awk:10` prints `int(cents/100)` and `cents % 100`. A negative net total, or any negative cents remainder, would print badly (e.g. `-5.-25`). Format using the absolute value plus a sign.
     - `lib/price.awk:12` rounds with `+0.5`, which rounds negative amounts the wrong way. That matters only if refunds for discounted customers should also be discounted.
     - With the order_id key in dedupe this is fine, as long as a refund has its own id. If a refund reuses the original order id, then the key would need to include the amount sign. Check the refund ids in the input.

## Hypotheses
- The timeouts are a red herring. With an order_id key in dedupe, retries are harmless. Test: run `sh bin/nightly.sh <orders.csv>` on a small CSV containing two northwind orders of the same dollar amount, one same-id retry, a negative amount, and an umbrella order.

## Open questions
- I found no orders input file in the repo. `bin/replay.sh` may create or replay one; I did not read it.
- Whether refunds should get the customer discount.

## Where to look first
- `lib/dedupe.awk:6`, `lib/price.awk:5-12` and `config/discounts.csv`, `lib/validate.sh:8`, `lib/invoice.awk:10`.

## Not examined
- `bin/replay.sh`, `lib/notify.sh`, `docs/OPERATIONS.md`, `README.md`.
- `logs/worker.log` and `logs/sync.log`: these are large, and the billing log was enough to establish all three causes.
