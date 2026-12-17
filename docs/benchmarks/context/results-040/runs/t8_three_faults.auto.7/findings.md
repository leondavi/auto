# Findings: the three invoice faults from 2026-12-04

**Summary:** I found three separate code and config bugs in the pipeline `bin/nightly.sh` (validate → dedupe → price → invoice). None of them is caused by the queue timeouts. Each one has a single fix location, listed below. I changed no files and ran no repro.

## Observations

1. **Dedupe groups orders by customer, day and whole-dollar amount, not by order id.** `lib/dedupe.awk:6`: `key = $2 "|" $3 "|" int($4 / 100)`
   - Resubmissions reuse the same order id. `lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`
   - The wrong key merges two different orders whose amounts fall in the same dollar bucket. `logs/billing.log` has `dedupe: dropped ORD-76315 as resubmission of ORD-76312`.
   - In `logs/worker.log`, those two are distinct northwind orders:
     - line 5515: `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
     - line 5527: `submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   - Running `awk '/dedupe: dropped/ && $6 != $NF' logs/billing.log` finds only 5 drops where the ids differ:
     - 75728 vs 75166: fourthcoffee, amounts 355225 vs 355245, so another wrong drop
     - 76315 vs 76312: the northwind case
     - 76402 vs 75389
     - 76421 vs 76117 (twice)
   - All the other drops are true resubmissions with the same id.
   - **Fix:** key on the order id, i.e. `key = $1`. Timeouts then cause no harm, so the timeout does not need raising.

2. **The discount lookup is case-sensitive and the config uses a capital letter.** `config/discounts.csv:4`: `Umbrella,15`, while `lib/price.awk:12`: `if ($2 in pct) $4 = int($4 * (100 - pct[$2]) / 100 + 0.5)`.
   - Orders use lowercase customer names (worker.log has e.g. `customer=northwind`).
   - **Fix:** lowercase the key in price.awk (`pct[tolower(d[1])]` and look up with `tolower($2)`), and/or fix the CSV row.
   - The CSV is a CRM export (`config/discounts.csv:1`), so it may come back capitalised. Normalising in code is the more durable fix.
   - It may also be worth trimming whitespace or `\r` from the fields.

3. **Validate rejects refunds because their amounts are negative.** `lib/validate.sh:8`: `$4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   - `logs/billing.log:2`: `2026-12-05T05:00:01Z billing WARN  validate: line 96: bad amount -1300` (many more follow).
   - **Fix:** allow an optional minus sign: `/^-?[0-9]+$/`.
   - Then check that `lib/invoice.awk:10` formats negative totals correctly. `int(cents/100)` and `cents % 100` give e.g. `-12.-50` for -1250, so the formatting needs to handle the sign separately.
   - Also check dedupe: once it keys on id, refunds should not collide with orders. Before the fix, a refund amount like -1300 would have its own bucket anyway.

## Hypotheses
- About 600 timeouts become same-id resubmissions, and dedupe removes them correctly. They are noise, not a cause. To test: after the fix, re-run the remaining id-mismatch awk check; it should be empty.

## Open questions
- No orders CSV for 2026-12-04 is in the repo, so I could not run `bin/nightly.sh` end to end.
- I have not looked at `bin/replay.sh`, `repro.sh` (if it exists) or `docs/OPERATIONS.md`. They may provide a test input.

## Where to look first
- `lib/dedupe.awk:6` (northwind)
- `lib/price.awk:8,12` and `config/discounts.csv:4` (umbrella)
- `lib/validate.sh:8` and `lib/invoice.awk:10` (refunds)

## Not examined
- `logs/sync.log`, `lib/notify.sh`, `bin/replay.sh`, `docs/OPERATIONS.md`, README. They were not needed to explain the three symptoms.
