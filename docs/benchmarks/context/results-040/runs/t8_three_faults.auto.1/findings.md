# Findings

**Summary:** There are three separate pipeline bugs, one for each complaint. None of them is caused by queue timeouts. The timeouts produce resubmissions with the same order id, and dedupe is supposed to drop those. Fix the three lib/config spots below and leave `QUEUE_TIMEOUT` (lib/queue.sh:4) alone.

## Observations

1. **northwind under-billed: dedupe uses the wrong key.** In lib/dedupe.awk:6:
   `  key = $2 "|" $3 "|" int($4 / 100)`
   The key is customer + day + whole dollars, not the order id. Two different small orders on the same day and in the same dollar bucket collide. Evidence in logs/billing.log:685:
   `dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   logs/worker.log:5515 and 5527 show they are distinct orders: `ORD-76312 ... amount=1240` and `ORD-76315 ... amount=1290`, both northwind 2026-12-04. Other false drops are at billing.log:402, 714, 725, 726. The README:9-10 contract says resubmissions keep the same order id. **Fix:** set `key = $1`.
2. **umbrella discount not applied: the name's case doesn't match.** config/discounts.csv:4: `Umbrella,15`. Orders use `umbrella` (billing.log:802: `customer=umbrella orders=40 discount=none`). The lookup at lib/price.awk:12 `if ($2 in pct)` is case-sensitive. **Fix:** lowercase the customer names in price.awk, both when loading (`pct[tolower(d[1])]`) and when looking up (`tolower($2)`). Fixing the CSV row as well is optional; it is a CRM export, so the code fix is the robust one.
3. **Refunds dropped: validate rejects negative amounts.** lib/validate.sh:8:
   `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   README:8 says refunds have a negative amount (`RFD-…` ids). billing.log:2 onward has many lines like `validate: line 96: bad amount -1300`. **Fix:** change the regex to `/^-?[0-9]+$/`.
   - Knock-on check: invoice.awk:10 formats with `int(cents/100)` and `cents % 100`. If a customer/day total goes negative, this prints something like `-3.-50`. Consider formatting via the sign and the absolute value. Price.awk's `int(x+0.5)` rounding on negatives is slightly asymmetric, but only matters for refunds to discounted customers.

## Hypotheses
- The 600+ timeouts are a red herring. docs/OPERATIONS.md:7-9 says the worker resubmits with the same order id, and once dedupe keys on `$1` that is enough to handle them.

## Open questions
- Whether a refund should be deduped by its own RFD id. With `key=$1` it will be, which is fine.
- Whether to lowercase the customer name in invoice output. Logs show it is already lowercase.

## Where to look first
lib/dedupe.awk:6, lib/price.awk:8 and :12, lib/validate.sh:8, plus lib/invoice.awk:10 for negative totals.
To repro: `sh bin/replay.sh logs/worker.log` produces the orders CSV, which then goes to `sh bin/nightly.sh` (I did not run either).

## Not examined
logs/sync.log (warehouse sync, irrelevant to the three bugs), bin/replay.sh internals, lib/notify.sh. I did not run the pipeline end to end.
