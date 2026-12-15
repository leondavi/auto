# Findings

**Summary:** I found all three causes. Each one is a bug in the pipeline code or config. None is caused by the queue timeout. The ~604 timeouts only create resubmissions with the same order id, and dedupe drops those correctly. Raising QUEUE_TIMEOUT would not fix any of the three complaints.

## Observations

1. **northwind missing order: the dedupe key is wrong.** `lib/dedupe.awk:6`
   `  key = $2 "|" $3 "|" int($4 / 100)`
   The key is customer + day + whole dollars. It ignores the order id, so two different orders with the same customer, day and dollar amount count as duplicates. Evidence: `logs/billing.log:685` `dedupe: dropped ORD-76315 as resubmission of ORD-76312`. In worker.log, `logs/worker.log:5515` is ORD-76312 northwind amount=1240 and `logs/worker.log:5527` is ORD-76315 northwind amount=1290. Both are 12 dollars, so they collide. Other wrong drops for different ids: billing.log:402 (ORD-75728 vs ORD-75166), :714, :725, :726. So other customers were probably underbilled too. Resubmissions keep the same order id (`lib/queue.sh:2` "resubmits the order (same order id)"), so the key should be `$1`, the order id.
   - Watch out: line 726 is identical to line 725, so the same id may arrive 3 times. Keying on `$1` handles that.

2. **umbrella discount not applied: the customer name has the wrong case.** `config/discounts.csv:4`
   `Umbrella,15`
   Orders use lowercase `umbrella` (worker.log). `lib/price.awk:12` `  if ($2 in pct) ...` matches case-sensitively, so the lookup misses. The log confirms it: `logs/billing.log:802` `customer=umbrella orders=40 discount=none`. Fix: change the config to `umbrella,15`. Optionally, also make price.awk match case-insensitively with `tolower` on both sides. Also check that the CSV has no stray CR or whitespace (not verified).

3. **Refunds dropped: validate rejects negative amounts.** `lib/validate.sh:8`
   `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   Refunds have ids like `RFD-0001` and negative amounts (`logs/worker.log:287` `refund order=RFD-0001 customer=umbrella day=2026-12-04 amount=-1300 for=ORD-75072`). The log shows them rejected: `logs/billing.log:2` `validate: line 96: bad amount -1300`, and more at lines 3–9 and beyond. Fix: allow `^-?[0-9]+$`.
   - Two follow-on problems once refunds get through:
     - (a) `lib/invoice.awk:10` formats with `int(cents/100)` and `cents%100`. If a day's total is negative, or if refunds are counted, this prints wrong output like `-1.-50`. Totals are likely still positive per customer, but the formatting should handle a negative sign.
     - (b) `invoice.awk:6` counts refunds in `orders=`. Decide whether they should count.
   - Also decide whether price.awk:12 should discount refunds. Applying the same percent to a refund is probably correct, because the refund reverses a discounted charge.

4. Queue timeouts: billing.log has 604 `dedupe: dropped` lines. Almost all have identical ids, meaning real resubmissions that dedupe handled correctly. This matches the "600+ timeouts" report. They are harmless once dedupe uses the order id.

## Hypotheses
- All three are proven from the code plus the logs. Not tested: running the pipeline. There is no orders.csv sample in the repo. `bin/replay.sh` might rebuild one from worker.log. Try `sh bin/replay.sh` and then `sh bin/nightly.sh <file>`.

## Open questions
- Should refunds count in `orders=`, and should the discount apply to them?
- Is dedupe by order id alone safe? Could a refund ever share an id with an order? Refund ids are RFD-*, so this looks fine.

## Where to look first
- `lib/dedupe.awk:6`: change the key to `$1`.
- `config/discounts.csv:4`: change to lowercase `umbrella`. Consider `tolower` in `lib/price.awk:8,12`.
- `lib/validate.sh:8`: allow a leading `-`. Then check negative handling in `lib/invoice.awk:10`.
- Leave `lib/queue.sh` unchanged. Do not raise QUEUE_TIMEOUT.

## Not examined
- `bin/replay.sh`, `lib/notify.sh`, `docs/OPERATIONS.md`, `logs/sync.log`, `README.md`. I didn't need them to explain the three complaints. Check OPERATIONS.md and README for any expected test or repro command.
