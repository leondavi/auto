# Findings

**Summary:** There are three separate bugs in the billing pipeline. None of them is caused by queue timeouts, so the queue timeout does not need to change. Fix `lib/dedupe.awk`, `lib/validate.sh`, and the customer-name match between `config/discounts.csv` and `lib/price.awk`. No files were changed and the pipeline was not re-run.

## Observations
1. **Dedupe uses the wrong key.** In `lib/dedupe.awk:6` the key is built from customer, day and whole dollars, not from the order id:
   `  key = $2 "|" $3 "|" int($4 / 100)`
   Because of this, two different orders from the same customer on the same day with the same whole-dollar amount count as duplicates. Evidence:
   - `logs/billing.log:685`: `dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   - In `logs/worker.log:5515` and `logs/worker.log:5527`, both are northwind orders on 2026-12-04, for amounts 1240 and 1290. Both map to 12 dollars, and each got its own ack, so they are two real orders.
   - Other wrong drops with different ids: `logs/billing.log:402`, `:714`, `:725` and `:726`.
   - The other roughly 600 drops are true resubmissions with the same id. That matches the 604 drops in `logs/billing.log:768`. The README requires "bill every order exactly once", and resubmissions keep the same order id (`lib/queue.sh:2`).
   - **Fix:** use the order id as the key: `key = $1`.
2. **Refunds are rejected by validation.** `lib/validate.sh:8` reads:
   `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 ...`
   This pattern does not accept negative amounts. Refunds are negative, with `RFD-` ids (`README.md:8`), for example `logs/worker.log:287` `refund order=RFD-0001 customer=umbrella ... amount=-1300`. `logs/billing.log:2` onward shows `validate: line 96: bad amount -1300` and similar lines.
   - **Fix:** allow an optional leading minus: `/^-?[0-9]+$/`.
3. **Umbrella discount never matches.** `config/discounts.csv:4` has `Umbrella,15`, but orders use the lowercase name `customer=umbrella` (worker.log). `lib/price.awk:12` does an exact, case-sensitive lookup: `if ($2 in pct) ...`
   - **Fix:** lowercase the names in `price.awk`, both when loading (`pct[tolower(d[1])]`) and when looking up (`tolower($2)`). Also, or instead, change the csv entry to `umbrella`. Lowercasing in code is safer because the csv comes from a CRM export.
4. **The timeouts are harmless.** `docs/OPERATIONS.md:8-9` says they are "noisy but harmless" once dedupe works correctly. Leave `lib/queue.sh` unchanged.

## Hypotheses
- **Refund discounts:** once refunds pass validation, `price.awk` will also apply the discount to negative amounts. That is probably correct, but `int(x+0.5)` rounds negative values toward zero in a slightly odd way. Check that umbrella's RFD-0001 (-1300) comes out as -1105.
- **Negative totals:** `invoice.awk` uses `int(cents/100)` and `cents%100`. If a customer/day total is negative, the printed number will be malformed (for example `-1.-5`). Check whether any total goes negative. If one does, format it using the absolute value plus a sign.

## Open questions
- Should refunds with the same RFD id also be deduplicated? Keying on `$1` handles that.

## Where to look first
`lib/dedupe.awk:6`, `lib/validate.sh:8`, `lib/price.awk:5-12` and `config/discounts.csv`. To test, run `sh bin/replay.sh logs/worker.log > orders.csv`, then `sh bin/nightly.sh orders.csv`. Write the output inside the repo folder, because `/tmp` is refused.

## Not examined
- `logs/sync.log`: it is the warehouse sync and is not relevant to these complaints.
- `bin/replay.sh` and `lib/notify.sh`.
- I did not run the pipeline.
