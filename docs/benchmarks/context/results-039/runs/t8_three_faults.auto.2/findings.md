# Findings

**Summary:** There are three separate bugs in the billing pipeline (`bin/nightly.sh`). None of them comes from the queue timeout. Timeouts cause resubmissions that reuse the same order id, and code that deduplicates by order id handles those correctly. No repository files were changed.

## Observations
1. **northwind order lost: dedupe uses the wrong key.** `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer, day and whole dollars, so two different orders from one customer with the same dollar amount collide. Evidence:
   - `logs/billing.log:685`: `2026-12-05T05:05:29Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   - `logs/worker.log:5515`: `2026-12-05T07:14:40Z worker[1] INFO  submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - `logs/worker.log:5527`: `2026-12-05T07:15:45Z worker[2] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. 1240 and 1290 cents both truncate to 12 dollars.
   - The same thing happened in 4 other places: billing.log:402 (ORD-75728 vs ORD-75166), 714 (ORD-76402 vs ORD-75389), and 725/726 (ORD-76421 vs ORD-76117). Every other drop has matching ids, which means it was a real resubmission.
   - **Fix:** key on the order id: `key = $1`. The comment in `lib/queue.sh:2` confirms that a resubmission keeps the same order id.
2. **umbrella discount not applied: case mismatch.** `config/discounts.csv:4`: `Umbrella,15`. The orders use `customer=umbrella`, but `lib/price.awk:8` (`pct[d[1]] = d[2]`) and `lib/price.awk:12` (`if ($2 in pct) ...`) compare case-sensitively. **Fix:** in price.awk, normalise both sides with `tolower`. The comment says the CSV is a CRM export, so it may be regenerated, and fixing only the CSV is fragile. Changing the CSV to lowercase as well is harmless.
3. **Refunds rejected by validation.** `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`. Refunds have negative amounts, for example `logs/worker.log:287` `... refund order=RFD-0001 customer=umbrella day=2026-12-04 amount=-1300 for=ORD-75072`, and get dropped: `logs/billing.log:2` `2026-12-05T05:00:01Z billing WARN  validate: line 96: bad amount -1300` (more of these follow on lines 3–7…). **Fix:** allow an optional minus sign: `/^-?[0-9]+$/`.
   - **Follow-on bug in `lib/invoice.awk:10`:** `int(cents/100)` and `cents%100` print negative or mixed totals wrongly (for example, -50 cents prints as `0.-50`). Format using the absolute value plus a sign.
   - In `lib/price.awk:12`, the `+0.5` rounding on negative amounts rounds toward +∞. That is minor, but check it.

## Hypotheses
- The 600+ timeouts are a red herring. Resubmissions with the same id are deduplicated correctly once the key is `$1`. To test, run the pipeline on a sample CSV containing two northwind orders of 1240 and 1290, an umbrella order, and a refund of -1300.

## Open questions
- I didn't find an orders CSV in the repo. `bin/replay.sh` may rebuild one from worker.log, but I didn't read it.
- I don't know whether a refund should get the customer's discount applied in price.awk. A refund is probably already the net amount, so check `for=` on the original order.

## Where to look first
`lib/dedupe.awk`, `lib/price.awk`, `lib/validate.sh`, `lib/invoice.awk`, and `bin/replay.sh` for testing.

## Not examined
`logs/sync.log`, `lib/notify.sh`, `docs/OPERATIONS.md` and `bin/replay.sh`. The causes above were already confirmed from the code and logs.
