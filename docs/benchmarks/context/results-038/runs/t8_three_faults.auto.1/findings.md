# Findings

**Summary:** There are three separate bugs in the billing pipeline (`bin/nightly.sh` → validate → dedupe → price → invoice), one for each complaint. None of them comes from the queue timeout. The timeouts only cause resubmissions with the same order id, and dedupe should drop those by id. Don't change `QUEUE_TIMEOUT` (`lib/queue.sh:4`).

## Observations

1. **Dedupe uses the wrong key (northwind).** `lib/dedupe.awk:6`
   `  key = $2 "|" $3 "|" int($4 / 100)`
   The key is customer + day + whole dollars, not the order id. Two different orders from the same customer on the same day with the same dollar amount get merged:
   - `logs/worker.log:5515` `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - `logs/worker.log:5527` `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   - `logs/billing.log:685` `billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   The comment at `lib/dedupe.awk:1-2` and `lib/queue.sh:2` both say a resubmission keeps the **same order id**, so the key should be `$1`. Real resubmissions show up as e.g. `logs/billing.log:54` `dedupe: dropped ORD-75004 as resubmission of ORD-75004`.

2. **Discount lookup is case-sensitive (umbrella).** `config/discounts.csv:4`
   `Umbrella,15`
   Orders use the lowercase name `customer=umbrella` (`logs/worker.log:11`). `lib/price.awk:12` `  if ($2 in pct) ...` matches exactly, so umbrella never matches. The billing log shows `price ... discount=none` lines (e.g. `logs/billing.log:769`). The CSV is a CRM export (`config/discounts.csv:1`), so the robust fix is to normalise case in `price.awk`, using `tolower(d[1])` when loading and `tolower($2)` when looking up. Fixing only the CSV is fragile because the next export would bring the bug back. A good fix would also trim whitespace / `\r`.

3. **Validate rejects refunds.** `lib/validate.sh:8`
   `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   Refunds have negative amounts, e.g. `logs/worker.log:287` `refund order=RFD-0001 customer=umbrella day=2026-12-04 amount=-1300 for=ORD-75072`. Every one is rejected: `logs/billing.log:2` `validate: line 96: bad amount -1300`, and so on for lines 3-9 onward. Fix: allow `/^-?[0-9]+$/`.
   - **Follow-on 1:** `lib/invoice.awk:10` formats totals with `int(cents/100)` and `cents%100`. If a customer's total ever goes negative, the output would be wrong (e.g. `-0.-50`). Totals for customers with refunds still look positive, but formatting the sign safely is worth doing.
   - **Follow-on 2:** `invoice.awk:6` `n[k]++` counts refunds as orders. Decide whether refunds should count toward `orders=`.
   - **Follow-on 3:** a refund for umbrella will also go through the discount in `price.awk`. That's arguably right if the refund is at list price, but this is an open question.

4. Queue timeouts: `lib/queue.sh:4` `QUEUE_TIMEOUT=${QUEUE_TIMEOUT:-30}`. Once dedupe keys on order id, the timeouts and resubmissions are harmless for billing. No change is needed.

## Hypotheses
- All three are proven from the code and logs above. To test, build a small orders.csv with these rows and run `sh bin/nightly.sh file.csv`:
  - two northwind orders with amounts 1240 and 1290
  - one duplicate row with the same order id
  - an umbrella order
  - a refund row with a negative amount

## Open questions
- Should refunds count in `orders=`? Should discounts apply to refunds?
- There was no orders.csv from last night in the repo, so I couldn't reproduce the invoice output exactly.

## Where to look first
- `lib/dedupe.awk:6`: change the key to `$1`.
- `lib/price.awk:8,12`: make the customer match case-insensitive.
- `lib/validate.sh:8`: allow a minus sign.
- `lib/invoice.awk:10`: make negative formatting safe.

## Not examined
- `lib/notify.sh`, `bin/replay.sh`, `docs/OPERATIONS.md`, `logs/sync.log`: not needed to explain the three complaints.
