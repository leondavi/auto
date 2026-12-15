# Findings

**Summary:** All three complaints come from three separate bugs in the billing pipeline. None of them is caused by queue timeouts. Timeout resubmissions keep the same order id, and dedupe would handle them fine if it keyed on the order id. Leave `lib/queue.sh` as it is.

## Observations
1. **northwind under-billed: dedupe key is wrong.** `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. This keys on customer, day and whole euros, not on the order id. Two different orders become one key.
   - logs/worker.log:5515 `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - logs/worker.log:5527 `submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   - logs/billing.log:685 `dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   - README.md:9-10 and lib/queue.sh:2 both say a resubmission reuses the **same order id**. Fix: `key = $1`.
2. **umbrella discount skipped: name case mismatch.** `config/discounts.csv:4`: `Umbrella,15`. Orders use the lowercase name `customer=umbrella` (worker.log:12). `lib/price.awk:12`: `  if ($2 in pct) ...` matches case-sensitively. Fix: in price.awk:8, normalise the name with `pct[tolower(d[1])]` and look it up with `tolower($2)`, so later CRM exports with different case still match. You could also lowercase the CSV entry, but that alone is fragile.
3. **refunds dropped: validation rejects negative amounts.** `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 ...`. README.md:8 says refunds are submitted with a negative amount (`RFD-…` ids). logs/billing.log:2 onward has `validate: line 96: bad amount -1300` and many more like it. Fix: change the pattern to `/^-?[0-9]+$/`.
4. **Second problem behind fix 3.** `lib/invoice.awk:10` prints `int(cents/100)` and `cents % 100`. With a negative total for a customer and day, this prints something like `-12.-50`. If a customer's day can net to a negative total, handle the sign separately. Positive totals are not affected.

## Hypotheses
- About 600 timeouts is noise, as docs/OPERATIONS.md:8-9 says. Raising the timeout would not fix any of the three problems.
- Once refunds pass validation, check that a refund (RFD id) cannot collide with an order in dedupe. With `key = $1` it can't. With the old key, an `RFD-…` refund could have been dropped too.

## Open questions
- Should discounts apply to refunds? price.awk would discount them as well, which is probably correct for a refund of a discounted order. I have not checked this.
- I did not run the pipeline. You can reproduce with `sh bin/replay.sh logs/worker.log > orders.csv` (inside the work dir) and then `sh bin/nightly.sh orders.csv`. Check that the replayed rows include the RFD lines.

## Where to look first
lib/dedupe.awk:6, config/discounts.csv:4 plus lib/price.awk:8,12, lib/validate.sh:8, lib/invoice.awk:10.

## Not examined
logs/sync.log (it is the warehouse sync and not related to billing), lib/notify.sh, and most of worker.log beyond the lines quoted above.
