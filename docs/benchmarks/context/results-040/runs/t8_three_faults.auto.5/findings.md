# Findings

**Summary:** There are three separate bugs in the billing pipeline (`bin/nightly.sh` → validate → dedupe → price → invoice), one for each complaint. None of them is caused by the queue timeouts. Resubmissions keep the same order id, so raising QUEUE_TIMEOUT is not needed and would not help. Nothing in the repo has been changed.

## Observations
1. **northwind under-billed: dedupe uses the wrong key.** `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`
   - The key is customer + day + whole dollars, not the order id. Two different orders from the same customer on the same day with the same dollar amount get merged.
   - `logs/worker.log:5515`: `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - `logs/worker.log:5527`: `submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both amounts are 12 whole dollars, so they collide.
   - `logs/billing.log:685`: `dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   - More false drops (dropped id ≠ original id): billing.log lines 402, 714, 725, 726, e.g. `dropped ORD-75728 as resubmission of ORD-75166`.
   - Real resubmissions keep the same id. `lib/queue.sh:2` says "resubmits the order (same order id)", and billing.log:54 shows `dropped ORD-75004 as resubmission of ORD-75004`.
2. **umbrella discount not applied: case mismatch in the config.** `config/discounts.csv:4`: `Umbrella,15`
   - Orders use lowercase customer names (e.g. `customer=northwind`).
   - `lib/price.awk:12`: `  if ($2 in pct) ...` is an exact-case lookup, so `umbrella` never matches.
3. **Refunds dropped: validation rejects negative amounts.** `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 ...`
   - Refunds have negative amounts. `logs/billing.log:2`: `validate: line 96: bad amount -1300` (and more on lines 3–6 and later).
4. **Timeouts are a red herring.** 622 lines in the logs match "timeout", e.g. `logs/worker.log:13` `queue  timeout after 30s order=ORD-75004, resubmitting (attempt 2/3)`. These resubmissions are harmless if dedupe uses the order id.

## Fixes (where they belong)
- `lib/dedupe.awk:6`: change to `key = $1`. The order id is the true identity of an order.
- `lib/price.awk`: lowercase the names on both sides, `pct[tolower(d[1])]` and `tolower($2) in pct`. Optionally also fix the CSV to `umbrella,15`. Fixing in code is more robust, because the CSV comes from a CRM export.
- `lib/validate.sh:8`: allow an optional minus sign: `/^-?[0-9]+$/`.
- Check `lib/invoice.awk:10` with negative totals. `int(c/100)` and `c%100` give e.g. `-0.-50`-style output for negative cents. Format by sign with the absolute value if a customer's total can go negative.

## Hypotheses
- I assume orders data has lowercase names everywhere. I did not check every customer.

## Open questions
- Should a refund be discounted for a discounted customer? price.awk currently applies the discount to any amount, negatives included. That seems right, but confirm.
- There is no orders.csv in the repo. To test, build a small CSV, or check whether `bin/replay.sh` rebuilds one from `logs/worker.log`.

## Where to look first
`lib/dedupe.awk`, `lib/price.awk`, `lib/validate.sh`, `config/discounts.csv`, `bin/replay.sh` (for testing).

## Not examined
`bin/replay.sh`, `lib/notify.sh`, `docs/OPERATIONS.md`, `README.md`, and most of `logs/sync.log`. They were not needed to explain the three symptoms.
