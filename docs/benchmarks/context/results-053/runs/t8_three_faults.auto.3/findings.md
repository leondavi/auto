# Findings

**Summary:** I found three separate bugs, one for each complaint. None of them is caused by the queue timeout, so raising QUEUE_TIMEOUT would fix nothing. The pipeline is bin/nightly.sh: validate.sh → dedupe.awk → price.awk → invoice.awk.

## Observations
1. **Refunds dropped:** `lib/validate.sh:8` `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`. Negative amounts (refunds) get rejected here. logs/billing.log contains 49 such warnings, e.g. `logs/billing.log:2` `2026-12-05T05:00:01Z billing WARN  validate: line 96: bad amount -1300`.
2. **northwind billed once for two orders:** `lib/dedupe.awk:6` `  key = $2 "|" $3 "|" int($4 / 100)`. The dedupe key is customer|day|whole dollars, not the order id. So two different small orders on the same day with the same dollar amount get merged. The header comment at lines 1-2 says resubmissions reuse the **same order id**, which `lib/queue.sh:2` confirms ("resubmits the order (same order id)"). The key should be `$1` (order_id).
3. **umbrella discount missing:** `config/discounts.csv:4` `Umbrella,15`. Customers in the data are lowercase (`logs/billing.log:802` `... price  customer=umbrella orders=40 discount=none`). `lib/price.awk:8` `    pct[d[1]] = d[2]` matches case-sensitively. Fix: lowercase the key in price.awk (`tolower(d[1])` and `tolower($2)`), which is more robust, and/or fix the CSV entry.
4. Queue timeouts only cause resubmissions with the same id. Once dedupe uses the order id they are harmless.

## Hypotheses
- Refund fix: allow an optional sign, `/^-?[0-9]+$/`. invoice.awk:10 formats negative totals wrongly (`int(cents/100)` and `cents%100` produce output like `-3.-50`), so handle the sign there if a customer/day total can go negative. Also check whether dedupe should treat a refund that shares the order id of its original order as a separate record. I didn't verify what refund rows use as their id: look at the raw data or logs/worker.log.

## Open questions
- I have no orders.csv input, so I ran nothing. I didn't check bin/replay.sh, which may be able to reproduce the night.
- I didn't check whether refund rows have unique order ids. If they reuse the original id, keying dedupe on `$1` alone would drop them, and you would need a key like `$1|sign`.

## Where to look first
lib/dedupe.awk, lib/validate.sh, lib/price.awk / config/discounts.csv, lib/invoice.awk (negative formatting).

## Not examined
logs/worker.log and logs/sync.log (big, and probably just the timeout noise), docs/OPERATIONS.md, lib/notify.sh, bin/replay.sh.
