# Findings: invoices for 2026-12-04

**Summary:** Three independent bugs in the pipeline, none caused by queue timeouts. Timeouts only make the worker resubmit the same order id, and dedupe should drop those. Raising QUEUE_TIMEOUT would fix none of the three. Causes are proven from code and logs. No fix has been applied yet.

## Observations

1. **Dedupe keys on customer, day and whole dollars, not on the order id. This is the northwind bug.**
   `lib/dedupe.awk:6` `  key = $2 "|" $3 "|" int($4 / 100)`
   Different orders from the same customer on the same day whose amounts round to the same dollar get treated as resubmissions. From `logs/billing.log:685`: `dedupe: dropped ORD-76315 as resubmission of ORD-76312`. In worker.log, ORD-76312 is northwind amount=1240 and ORD-76315 is northwind amount=1290. Both give int(/100)=12.
   Other wrong drops, where the dropped id differs from the kept id: billing.log lines 402 (fourthcoffee ORD-75728 355225 vs ORD-75166 355245), 714 (wernham ORD-76402 vs ORD-75389), and 725-726 (vandelay ORD-76421 vs ORD-76117). Other customers were under-billed too.
   Fix: `key = $1` (the order id). The comment in the file says resubmissions reuse the same order id, and every legitimate drop in the log has the same id on both sides.

2. **The discount does not match because of case.**
   `config/discounts.csv:4` `Umbrella,15`. Orders use lowercase `customer=umbrella` (worker.log). Globex and initech are lowercase and work.
   `lib/price.awk:8` `    pct[d[1]] = d[2]` and `lib/price.awk:12` `  if ($2 in pct) $4 = int($4 * (100 - pct[$2]) / 100 + 0.5)` compare case-sensitively.
   Fix: lowercase the key on both sides in price.awk (`tolower(d[1])` and `tolower($2)`). That is robust because the file is a CRM export. Also correct the csv entry to `umbrella`. Fixing the data alone would let this happen again.

3. **Validation rejects refunds.**
   `lib/validate.sh:8` `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   Refunds have negative amounts. billing.log has 50 `bad amount -NNNN` warnings, for example `validate: line 96: bad amount -1300`, which matches worker.log `refund order=RFD-0001 customer=umbrella day=2026-12-04 amount=-1300 for=ORD-75072`.
   Fix: allow an optional minus sign, `/^-?[0-9]+$/`. Then check the downstream code with negatives:
   - dedupe: refund ids are RFD-*, which is fine once the key is the order id.
   - price.awk: the discount applies to refunds too. Is that the right policy? For a discounted customer the refund should probably be the discounted amount, so it is likely fine. Also, int(x+0.5) rounds negatives asymmetrically.
   - **invoice.awk END:** `int(cents[k] / 100), cents[k] % 100` gives malformed output for negative totals, e.g. "-0.-50". It only matters if a day's net total is negative. Worth hardening.

4. **replay.sh drops refunds as well.** `bin/replay.sh:5` `awk '/ INFO  submit / {` only picks up `submit` lines. Refunds are logged as `INFO  refund ...` (with an extra `for=` field). So replaying last night by hand (docs/OPERATIONS.md:17-18) would also lose refunds even after the validate fix. Extend the pattern to `/ INFO  (submit|refund) /`. The field parsing is key=value, so `for=` is harmless.

5. **The timeouts are a red herring.** 615 timeout lines in worker.log. `docs/OPERATIONS.md:8-9` says they are "noisy but harmless, because the pipeline drops resubmissions (lib/dedupe.awk)". That only holds once dedupe keys on the order id. `lib/queue.sh` must not change.

## Hypotheses
- All three are proven above. To verify the fixes: `sh bin/replay.sh logs/worker.log > /tmp/o.csv; sh bin/nightly.sh /tmp/o.csv`, which writes outside the repo. Expected results:
  - northwind shows both ORD-76312 and ORD-76315.
  - umbrella's total is reduced by 15%.
  - The refunds lower the totals.
  - stderr shows no `bad amount` lines.
  - Every `dedupe: dropped X as resubmission of Y` line has X==Y.
- I did not run this myself. `sh bin/*` is allowed, but /tmp redirection was not tried.

## Open questions
- worker.log has submissions after the billing run's 05:00Z start, e.g. ORD-76312 at 07:14Z. Perhaps the export cutoff or the log timestamps differ. This does not affect the causes.
- Should discounts apply to refunds? (See 3.)
- Is there a test or `repro.sh` script? None exists in the repo.

## Where to look first
- `lib/dedupe.awk:6`: wrong dedupe key (northwind).
- `lib/price.awk:8,12` and `config/discounts.csv:4`: case mismatch (umbrella).
- `lib/validate.sh:8`: rejects negative amounts (refunds). Also `bin/replay.sh:5`, and `lib/invoice.awk` for negative formatting.

## Not examined
- I did not look at sync.log content beyond confirming it has no timeout lines. It is background load and irrelevant to billing logic.
- lib/notify.sh is not part of the nightly run.
- I did not execute the pipeline end to end.
