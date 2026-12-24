# Findings

**Summary:** All three complaints come from three separate bugs in the billing pipeline (`bin/nightly.sh` → validate → dedupe → price → invoice). None of them is caused by the queue timeout. Retries resend the same order id, and dedupe would handle them correctly if it keyed on the order id. Nothing has been changed yet.

## Observations
1. **Northwind order dropped: dedupe uses the wrong key.** `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer + day + whole dollars, not the order id. So two different small orders with the same dollar amount get merged into one.
   - Evidence: `logs/billing.log:685`: `2026-12-05T05:05:29Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   - Those are two different northwind orders: `logs/worker.log:5515` `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5527` `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both are 12 dollars.
   - Other drops where the two ids differ (also wrong drops): billing.log:402 (75728 vs 75166), 714 (76402 vs 75389), 725/726 (76421 vs 76117). Found with `awk '/dedupe: dropped/ && $6!=$NF' logs/billing.log`.
   - `lib/queue.sh:2` says resubmits keep the "(same order id)". So the fix is `key = $1`.
2. **Umbrella discount missing: customer name case doesn't match.** `config/discounts.csv:4`: `Umbrella,15`. Orders use the lowercase `umbrella`, and `lib/price.awk:8` `    pct[d[1]] = d[2]` / `:12` `  if ($2 in pct) ...` match case-sensitively. Evidence: `logs/billing.log:802` `... price  customer=umbrella orders=40 discount=none`. Fix: lowercase the names in price.awk (`pct[tolower(d[1])]` and `tolower($2)`), plus/or fix the CSV. Fixing the code is more robust, because the CSV is a CRM export (see its header).
3. **Refunds rejected by validation.** `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`. Negative amounts are rejected. Evidence: `logs/billing.log:2` `... WARN  validate: line 96: bad amount -1300` (many more lines follow). Fix: `/^-?[0-9]+$/`.
   - Knock-on effect in `lib/invoice.awk:10`: `int(cents/100)` and `cents%100` print wrongly for a negative total (for example -1300 gives `-13.00`, but -50 gives `0.-50`). Format the sign separately if totals can go negative. A refund can also be deduped wrongly under the old key, but `key=$1` fixes that.
   - price.awk rounds a negative amount with `+0.5`. The result is close enough, but a refund rounds slightly differently from an order of the same size.

## Hypotheses
- The 600+ timeouts are a red herring. Retries keep the same id, so `key=$1` dedupes them correctly. Test: feed a CSV with a repeated id plus two distinct same-dollar orders, and check that the repeat collapses and the distinct orders both stay.

## Open questions
- No sample orders.csv in the repo. You need to build one to test, then run `sh bin/nightly.sh file.csv`. `bin/replay.sh` may help; I did not read it.

## Where to look first
- lib/dedupe.awk, lib/price.awk, lib/validate.sh, lib/invoice.awk (negative formatting).

## Not examined
- bin/replay.sh, lib/notify.sh, docs/OPERATIONS.md, logs/sync.log. They don't appear to be part of the invoice pipeline.
