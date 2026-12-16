# Findings: three invoice faults, 2026-12-04

**Summary:** I found three separate bugs, one for each complaint. The queue timeout causes none of them. The fixes go in `lib/dedupe.awk`, `config/discounts.csv` (or `lib/price.awk`) and `lib/validate.sh`. Do not change `lib/queue.sh`.

## Observations
1. **Northwind order lost (dedupe key is wrong).** `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer, day and whole dollars, not the order id. Two different orders from the same customer on the same day with a similar amount get merged. Evidence:
   - `logs/billing.log`: `dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   - `logs/worker.log`: `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both amounts give int(/100)=12.
   - The same bug also dropped real orders from fourthcoffee (ORD-75728 merged into 75166), wernham (76402 into 75389) and vandelay (76421 into 76117). I found these with `awk '/dedupe: dropped/ && $6 != $10' logs/billing.log`.
   - The worker resubmits with the **same order id** (`lib/queue.sh:2`, "resubmits the order (same order id)"), so the key should be `$1` (order id).
2. **Umbrella discount not applied (case mismatch).** `config/discounts.csv:4`: `Umbrella,15`. Orders use lowercase `customer=umbrella`. The lookup in `lib/price.awk:12`, `  if ($2 in pct) $4 = ...`, is case-sensitive. `logs/billing.log:802`: `price  customer=umbrella orders=40 discount=none`. Fix: lowercase the key in price.awk (`pct[tolower(d[1])]` and `tolower($2) in pct`), and/or correct the CSV. Doing it in price.awk protects against future CRM exports.
3. **Refunds dropped (validation rejects negative amounts).** `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 ...`. Refunds have negative amounts. `logs/billing.log:2`: `validate: line 96: bad amount -1300` (more lines follow). The worker log has 49 `refund` lines, for example `refund order=RFD-0001 customer=umbrella day=2026-12-04 amount=-1300 for=ORD-75072`. Fix: allow an optional leading minus, `/^-?[0-9]+$/`.
4. **Timeouts do no harm.** `logs/worker.log` has 615 lines that match `timeout`. Retries keep the same id, so a dedupe keyed on order id handles them. `docs/OPERATIONS.md:11-13` says not to raise the timeout.

## Hypotheses / follow-on checks
- `lib/invoice.awk:10` formats with `int(cents/100)` and `cents % 100`. Once refunds are included, a negative or near-zero total would print wrong (for example -0.-50). Test this with a customer whose net total is negative or has a fractional negative part, and format with the absolute value plus a sign.
- `bin/replay.sh:5` only collects ` INFO  submit ` lines, so a replay leaves out the `refund` lines (format: `refund order=RFD-.. customer=.. day=.. amount=-N for=ORD-..`). To reproduce the refund fix via replay, replay.sh also has to match ` refund `.
- dedupe.awk receives refunds (RFD-ids). With an order-id key they are unique, so that works.

## Open questions
- Should Umbrella's 15% discount also apply to Umbrella's refunds? Currently price.awk would discount refunds too, which is probably correct (it refunds the discounted price).
- I don't know where the real orders.csv for the night is. Only the logs are available.

## Where to look first
`lib/dedupe.awk:6`, `lib/price.awk:8,12`, `config/discounts.csv:4`, `lib/validate.sh:8`, then `lib/invoice.awk:10` and `bin/replay.sh:5`.

## Not examined
`logs/sync.log` (the warehouse sync, which looks unrelated), `lib/notify.sh`, and the debug lines in worker.log beyond targeted searches. I have not changed or run anything.
