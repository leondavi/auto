# Findings

**Summary:** I found three separate code/config bugs, one for each complaint. None of them is caused by the queue timeout. The timeouts only produce resubmissions with the same order id, and a correct dedupe handles those. Do not touch `lib/queue.sh`.

## Observations
1. **northwind missed order: dedupe uses the wrong key.** In `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer, day and whole dollars, not the order id. Two different small orders from one customer on one day with the same dollar amount get merged.
   - Evidence: `logs/worker.log:5515` `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5527` `submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both are $12.
   - billing.log has `dedupe: dropped ORD-76315 as resubmission of ORD-76312`.
   - Other wrong drops with a different id: ORD-75728/75166, ORD-76402/75389, ORD-76421/76117 (twice). Found with `awk "/dropped/ && \$6 != \$10" logs/billing.log`.
   - `lib/queue.sh:2` says resubmissions keep the "same order id". So the fix is: key on `$1` (order_id).
2. **umbrella discount not applied: case mismatch.** In `config/discounts.csv:4`: `Umbrella,15`. Orders use lowercase `umbrella`. `lib/price.awk:12` `  if ($2 in pct) ...` is an exact match. Fix: lowercase the key in price.awk (e.g. `pct[tolower(d[1])]` and look up `tolower($2)`), and/or correct the CSV. The CSV header says "from the CRM export", so a code-side normalisation is more robust.
3. **Refunds dropped: validation rejects negative amounts.** In `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 ...`. In billing.log, lines 2 onward read e.g. `validate: line 96: bad amount -1300`. Fix: allow an optional leading minus, `/^-?[0-9]+$/`.
   - Also check `lib/invoice.awk:10`. `int(cents/100)` and `cents % 100` print wrongly for a negative total (e.g. -1300 → "-13.00" is fine, but -50 → "0.-50"). Format using the absolute value plus a sign.
4. Dedupe total: `dedupe done kept=1496 dropped=604`, which matches the ~600 timeouts. Those are legitimate drops.

## Hypotheses
- I have not checked whether price.awk should discount refunds as well. Discounting them symmetrically seems right.

## Open questions
- Whether a refund line uses the original order's id. If it did, dedupe on `$1` alone would drop it. The id format in the rejected lines was not checked. A key of `$1` plus the sign of the amount would be safe.

## Where to look first
`lib/dedupe.awk`, `lib/price.awk`, `lib/validate.sh`, `lib/invoice.awk`. The pipeline is in `bin/nightly.sh`.

## Not examined
`bin/replay.sh`, `lib/notify.sh`, `docs/OPERATIONS.md`, `logs/sync.log`. I did not run the pipeline because there is no orders CSV in the repo.
