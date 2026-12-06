# Findings: 2026-12-04 invoice complaints

**Summary:** All three complaints are pipeline bugs, not queue problems. Timeouts are harmless. (1) dedupe keys on customer+day+whole dollars, not order id, so it merges distinct orders. (2) The discount config says `Umbrella` but the data says `umbrella`, so the lookup misses. (3) validate rejects negative amounts, so it drops every refund. Don't raise QUEUE_TIMEOUT.

## Observations

1. **northwind lost order: dedupe key is wrong.** `lib/dedupe.awk:6` `  key = $2 "|" $3 "|" int($4 / 100)` uses customer|day|dollars. Two separate orders, ORD-76312 (1240 cents) and ORD-76315 (1290 cents), both give `12`:
   - `logs/worker.log:5515` `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - `logs/worker.log:5527` `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   - `logs/billing.log:685` `2026-12-05T05:05:29Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`

   README says resubmissions keep "the same order id". So the key should be `$1` (order id). Refunds have their own `RFD-` ids, so keying on the id is safe for them too.
2. **umbrella discount not applied: case mismatch.** `config/discounts.csv:4` `Umbrella,15`, but orders use `umbrella`. `lib/price.awk:13` `  if ($2 in pct) $4 = int($4 * (100 - pct[$2]) / 100 + 0.5)` matches case-sensitively. Result: `logs/billing.log:802` `... price  customer=umbrella orders=40 discount=none`. Fix: lowercase the key in price.awk (`pct[tolower(d[1])]`, look up with `tolower($2)`), plus fix the CSV. The CSV comment says it is a "CRM export", so it may come back capitalised; normalising in code is the safer fix.
3. **Refunds dropped by validate.** `lib/validate.sh:9` `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }` rejects a leading `-`. README says refunds are "submitted like orders, with a negative amount (`RFD-…` ids)". The billing log shows 52 validate warnings, 49 of them `bad amount -NNNN`, e.g. `logs/billing.log:2` `2026-12-05T05:00:01Z billing WARN  validate: line 96: bad amount -1300`. The worker log has 49 ` refund ` lines (e.g. `logs/worker.log:287` `... INFO  refund order=RFD-0001 customer=umbrella day=2026-12-04 amount=-1300 for=ORD-75072`). Fix: allow `^-?[0-9]+$`.
   - Check after the fix: `lib/invoice.awk` prints `int(cents/100)` and `cents % 100`. If a customer/day total goes negative, `%02d` of a negative remainder prints badly (e.g. `-0.-50`). Not likely for these totals, but worth guarding.
   - price.awk rounding on negative amounts: `int(x + 0.5)` rounds toward zero differently for negatives. This only matters for umbrella refunds (1 cent at most).
4. **replay.sh also misses refunds.** `bin/replay.sh:5` `awk '/ INFO  submit / {` matches only `submit` lines, and refunds are logged as `INFO  refund`. Re-running the night by hand (docs/OPERATIONS.md) would silently drop refunds even after the validate fix. Extend it to match `/ INFO  (submit|refund) /`. Note it emits one row per attempt; that is fine once dedupe keys on order id.
5. **Timeouts are a red herring.** `grep -c timeout logs/worker.log` gives 615. Resubmissions use the same order id (billing.log:54 onwards: `dedupe: dropped ORD-75004 as resubmission of ORD-75004`), so dedupe on order id handles them. `docs/OPERATIONS.md` says not to raise the timeout.

## Hypotheses
- These are the full causes. To test: `sh bin/replay.sh logs/worker.log > /tmp/o.csv; sh bin/nightly.sh /tmp/o.csv` before and after (needs the replay fix to include refunds). Expected after the fix: northwind count +1 (ORD-76315), umbrella total 15% lower, and refund customers' totals reduced.

## Open questions
- billing.log timestamps (05:05) are earlier than worker.log lines 5515+ (07:14 on 12-05) that it references. That is a log oddity, possibly clock skew; I didn't pursue it.
- The 3 non-refund validate warnings weren't inspected (`grep validate logs/billing.log | grep -v 'bad amount -'`).
- Should a refund that refers back (`for=ORD-…`) to an order dropped elsewhere be handled specially? I assumed not.

## Where to look first
`lib/dedupe.awk:6`, `lib/price.awk:9,13` + `config/discounts.csv:4`, `lib/validate.sh:9`, `bin/replay.sh:5`, then `lib/invoice.awk:11` for negatives.

## Not examined
`logs/sync.log` (warehouse sync, no timeouts or billing errors; irrelevant to the three complaints). `lib/notify.sh` (not part of nightly). I didn't run the pipeline end to end.
