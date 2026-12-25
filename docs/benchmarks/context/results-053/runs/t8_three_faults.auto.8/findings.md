# Findings

**Summary:** All three faults are in the billing pipeline (`bin/nightly.sh` → validate → dedupe → price → invoice). None is caused by the queue timeouts, so raising QUEUE_TIMEOUT would fix nothing. Each fault is a one-line fix: dedupe key, discount customer-name case, and the refund amount regex.

## Observations

1. **Dedupe keys on customer, day and whole dollars, not on order id** (northwind)
   - `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`
   - Two different orders from the same customer on the same day with the same dollar amount get merged. The evidence:
     - `logs/billing.log:685`: `2026-12-05T05:05:29Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
     - `logs/worker.log:5515`: `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
     - `logs/worker.log:5527`: `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
     - These are separate orders, each acked on attempt 1. 1240 and 1290 cents both truncate to 12 dollars.
   - The comment at `lib/queue.sh:2` says resubmissions keep the **same order id**. So the key should be `$1` (order id).
   - I found 4 other wrong drops (dropped id ≠ original id), at `logs/billing.log:402,714,725,726` (ORD-75728/75166, ORD-76402/75389, ORD-76421/76117 twice). The fix should restore these too. I did not check which customers they belong to.
   - All the other dedupe drops are same-id resubmissions, which is correct.

2. **The discount config has "Umbrella" with a capital U, but order data uses "umbrella"**
   - `config/discounts.csv:4`: `Umbrella,15`
   - `lib/price.awk:12`: `  if ($2 in pct) $4 = int($4 * (100 - pct[$2]) / 100 + 0.5)`. This is a case-sensitive lookup.
   - `logs/billing.log:802`: `2026-12-05T05:06:18Z billing DEBUG price  customer=umbrella orders=40 discount=none`
   - Fix: lowercase the key in price.awk (`pct[tolower(d[1])]` and look up `tolower($2)`). Trim whitespace too, since the file comes from a CRM export. Could also fix the CSV, but the code fix protects against future CRM exports.

3. **validate.sh rejects negative amounts, which drops every refund**
   - `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   - `logs/billing.log:2`: `2026-12-05T05:00:01Z billing WARN  validate: line 96: bad amount -1300`, followed by many similar lines (-2575, -2750, ...).
   - Fix: allow an optional leading minus sign: `/^-?[0-9]+$/`.
   - Knock-on effects to check once refunds get through:
     - `lib/invoice.awk:10` formats with `int(cents/100)` and `cents % 100`. A negative or mixed total will print badly, e.g. -1300 → "-13.00" is fine, but -1250 → "-12.-50". Use the absolute value for the cents part and add the sign yourself.
     - `lib/dedupe.awk` with the current key could merge a refund with an order. That goes away once the key is the order id.

4. **Queue timeouts are a distraction.** Retries resubmit with the same order id (`lib/queue.sh:1-3`), and dedupe drops those correctly by id. Leave `QUEUE_TIMEOUT=${QUEUE_TIMEOUT:-30}` (`lib/queue.sh:4`) unchanged.

## Hypotheses
- The fixes above should resolve all three complaints. I could not verify end to end because there is no orders.csv in the repo. To test, build a small CSV with: two northwind orders of 1240 and 1290 on 2026-12-04; a same-id duplicate; one "umbrella" order; and one refund of -1250. Run `sh bin/nightly.sh test.csv`. Check `bin/replay.sh` too, which may replay the night's input.

## Open questions
- Is a refund's order id distinct from the original order's id? If a refund reused the original id, dedupe-by-id would drop it. Check worker.log for refund submits.
- Should refunds count toward `orders=` in invoice.awk?

## Where to look first
- `lib/dedupe.awk:6`, `lib/price.awk:5-12`, `lib/validate.sh:8`, `lib/invoice.awk:10`

## Not examined
- `bin/replay.sh`, `lib/notify.sh`, `docs/OPERATIONS.md`, `README.md`, and `logs/sync.log`. I read only small parts of worker.log, and nothing more seemed needed.
