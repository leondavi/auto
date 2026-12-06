# Findings: 2026-12-04 invoice faults

**Summary:** All three complaints come from bugs in the billing pipeline. The queue timeouts are not the cause, so QUEUE_TIMEOUT should stay as it is. (1) `lib/dedupe.awk` keys on customer|day|whole-dollars, not order id. (2) `config/discounts.csv` lists `Umbrella` with a capital U. (3) `lib/validate.sh` rejects negative amounts, which drops every refund.

## Observations
1. **Dedupe key is wrong** (`lib/dedupe.awk:5`): `  key = $2 "|" $3 "|" int($4 / 100)`
   - northwind's small orders ORD-76312 (`amount=1240`, logs/worker.log:5515) and ORD-76315 (`amount=1290`, logs/worker.log:5527) have the same key `northwind|2026-12-04|12`.
   - logs/billing.log:685: `2026-12-05T05:05:29Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   - Genuine resubmissions keep the same order id (`attempt=2/3`, e.g. worker.log:141/143 ORD-75036). Fix: `key = $1`. The README says the pipeline "must bill every order exactly once", and the order id is the identity.
2. **Discount name has the wrong case** (`config/discounts.csv:4`): `Umbrella,15`. Orders use `customer=umbrella`, and `lib/price.awk:13` (`if ($2 in pct) ...`) is an exact, case-sensitive match.
   - logs/billing.log:802: `... price  customer=umbrella orders=40 discount=none`
   - Fix: lowercase the customer key in price.awk on both sides (robust), and/or correct the CSV to `umbrella,15`. The CSV header says it comes "from the CRM export", so a lowercase compare in price.awk survives future exports.
3. **Refunds rejected by validate** (`lib/validate.sh:8`): `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   - logs/billing.log:2: `2026-12-05T05:00:01Z billing WARN  validate: line 96: bad amount -1300` (49 such lines). This matches worker.log:287: `refund order=RFD-0001 customer=umbrella day=2026-12-04 amount=-1300 for=ORD-75072`.
   - The README says refunds are submitted "with a negative amount (`RFD-…` ids)". Fix: `/^-?[0-9]+$/` (optionally allow `-` only for `RFD-` ids).
   - Downstream follow-up: `lib/invoice.awk:11` formats with `int(cents/100)` and `cents % 100`. If a customer-day total ever went negative, the output would be wrong (e.g. `-0.-50`). That's unlikely for real totals, but worth noting. price.awk handles a negative amount correctly (int rounds toward zero; the +0.5 shifts it slightly; acceptable).
4. **Replay tool skips refunds** (`bin/replay.sh:5`): `awk '/ INFO  submit / {`. Refunds are logged as ` INFO  refund ` lines, so `sh bin/replay.sh logs/worker.log` produces no RFD rows, and a re-run can't reproduce fault 3. To test refunds, also match `/ INFO  (submit|refund) /`. The `for=` field is extra, but the code only reads named keys, so that's fine.
5. Timeouts: logs/worker.log has 615 lines mentioning "timeout". docs/OPERATIONS.md says they are "noisy but harmless" because dedupe drops resubmissions. That holds once dedupe keys on order id. No timeout change is needed.

## Hypotheses
- None open for the three faults; each is shown directly in the logs. Test: after the fixes, run `sh bin/replay.sh logs/worker.log > orders.csv && sh bin/nightly.sh orders.csv` (after the replay.sh fix). Expect northwind orders=43, umbrella's total about 15% lower than the 93982.97 at billing.log:841 (minus its refunds), and refunds reducing totals. (I didn't run it: writing a temp file outside the repo needed approval.)

## Open questions
- Whether ops wants the CSV corrected as well as the code made case-insensitive (I'd do both).
- Whether a resubmission ever arrives with a changed amount. I saw none; keying on `$1` alone is correct either way.

## Where to look first
`lib/dedupe.awk:5`, `config/discounts.csv:4` + `lib/price.awk:9-13`, `lib/validate.sh:8`, `bin/replay.sh:5` (for testing).

## Not examined
logs/sync.log (warehouse sync noise, no refund/discount content), lib/notify.sh (not in the pipeline), lib/queue.sh (only settings; must not change).
