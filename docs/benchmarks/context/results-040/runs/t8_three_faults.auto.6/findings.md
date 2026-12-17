# Findings

**Summary:** Three independent code/config bugs in the nightly pipeline (`bin/nightly.sh` → validate → dedupe → price → invoice). The queue timeouts are not the cause: resubmissions keep the same order id and could be deduped on it safely. Do not change `lib/queue.sh`.

## Observations
1. **Missing northwind order: dedupe uses the wrong key.** `lib/dedupe.awk:6`: `key = $2 "|" $3 "|" int($4 / 100)`. The key is customer, day and whole dollars, not order_id. Two different orders from one customer on one day with the same dollar amount get merged. The header comment at `lib/dedupe.awk:2` says resubmissions keep the same order id (also `lib/queue.sh:2`: "resubmits the order (same order id)"). Evidence: `logs/billing.log:685`: `dedupe: dropped ORD-76315 as resubmission of ORD-76312`. Other drops with different ids are at lines 402, 714, 725 and 726. Every other drop has matching ids.
   - Fix: `key = $1`.
2. **Umbrella discount not applied: case mismatch.** `config/discounts.csv:4`: `Umbrella,15`. Customers are lowercase, and the lookup `lib/price.awk:12`: `if ($2 in pct) ...` is case-sensitive.
   - Fix: lowercase the config entry, or better, use `pct[tolower(d[1])]` at `lib/price.awk:8` and `tolower($2)` at line 12. Doing both is fine.
3. **Refunds are dropped by validate.** `lib/validate.sh:8`: `$4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 ...`. This rejects negative amounts. Evidence: `logs/billing.log:2`: `validate: line 96: bad amount -1300`, followed by many more lines like it.
   - Fix: `/^-?[0-9]+$/`.
4. **Follow-on risk once refunds pass.** `lib/invoice.awk:10` prints `int(cents[k] / 100), cents[k] % 100` with `%d.%02d`. A negative total such as -1300 would print as `-13.00`, but -1250 would print `-12.-50`. Format the absolute value with a sign. `lib/price.awk:12` rounding with `+0.5` also rounds negatives asymmetrically. Minor. dedupe `int($4/100)` goes away with fix 1.

## Hypotheses
- The 600+ queue timeouts only cause same-id resubmissions. With the dedupe key set to order_id they are harmless. To test, rerun with fix 1 and check that every "dropped X as resubmission of Y" line has X==Y.

## Open questions
- No orders CSV is in the repo (the source was `queue-export-2026-12-04.csv`), so the fixes have not been run end to end. The next agent should build a small test CSV: two northwind orders with the same dollar amount, an umbrella order, and a refund. Run it with `sh bin/nightly.sh test.csv`.

## Where to look first
- `lib/dedupe.awk:6`, `config/discounts.csv:4` / `lib/price.awk:8,12`, `lib/validate.sh:8`, `lib/invoice.awk:10`.

## Not examined
- `logs/worker.log` and `logs/sync.log` (timeout noise), `bin/replay.sh`, `lib/notify.sh`, `docs/OPERATIONS.md`. They are not needed for the three causes.
