# Findings

**Summary:** There are three independent bugs in the billing pipeline (`bin/nightly.sh`: validate → dedupe → price → invoice). The queue timeouts are not the cause of any of them. Raising `QUEUE_TIMEOUT` would only cut down on legitimate same-id resubmissions. No files were changed.

## Observations

1. **Dedupe keys on customer, day and whole dollars, not on the order id** (northwind lost an order).
   - `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`
   - The comment at `lib/dedupe.awk:2` says resubmissions keep the same order id, and so does `lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`
   - `logs/billing.log:685`: `dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   - In worker.log these are two separate northwind orders, both attempt=1: `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `submit order=ORD-76315 ... amount=1290 attempt=1`. Both are $12.xx, so they get the same key.
   - Other wrong drops where the ids differ: billing.log lines 402 (ORD-75728 vs ORD-75166, fourthcoffee, 355225 vs 355245), 714, 725 and 726. All other dedupe drops are genuine same-id resubmissions.
2. **The discount lookup is case-sensitive** (umbrella got no discount).
   - `config/discounts.csv:4`: `Umbrella,15`
   - `lib/price.awk:12`: `  if ($2 in pct) $4 = int($4 * (100 - pct[$2]) / 100 + 0.5)`
   - billing.log: `price  customer=umbrella orders=40 discount=none`
3. **Validate rejects negative amounts, so every refund is dropped.**
   - `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   - billing.log, from line 1 on: `validate: line 96: bad amount -1300`, and many more like it.

## Where the fix belongs
- `lib/dedupe.awk`: key on `$1` (the order id) only.
- `lib/price.awk`: lowercase the customer when loading (`tolower(d[1])`) and when looking it up (`tolower($2)`). Fixing the CSV casing as well is optional, but the code fix is more robust.
- `lib/validate.sh:8`: allow an optional leading minus, e.g. `/^-?[0-9]+$/`.
- `lib/invoice.awk:10`: once refunds get through, negative totals will print wrongly. `int(c/100)` and `c%100` both come out negative, so -1300 prints as `-13.00` but -1250 prints as `-12.-50`. Handle the sign separately. Also check whether `price.awk` should discount refunds; it probably should, for consistency.

## Hypotheses / Open questions
- I couldn't find a sample orders.csv in the repo, so I haven't run `bin/nightly.sh`. Check `bin/replay.sh` to see whether it can rebuild the input from `logs/worker.log`, and use that to test.
- I haven't checked whether refunds would be dropped by dedupe by mistake. Once dedupe keys on the order id, they shouldn't be.

## Not examined
`docs/OPERATIONS.md`, `lib/notify.sh`, `bin/replay.sh` and `logs/sync.log`, all because of the time budget. I only skimmed `worker.log` for the ids above.
