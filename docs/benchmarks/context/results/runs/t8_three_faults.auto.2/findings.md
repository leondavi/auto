# Findings: 2026-12-04 invoice complaints

**Summary:** Three separate bugs, none caused by queue timeouts (timeouts only create same-order-id resubmissions, which are harmless if dedupe keys on order id). (1) dedupe keys on customer+day+whole-dollars instead of order id; (2) discounts.csv lists `Umbrella`, workers emit `umbrella`, and price.awk compares case-sensitively; (3) validate.sh rejects negative amounts, so every refund is dropped (and replay.sh doesn't even extract `refund` lines). Nothing changed in the repo.

## Observations
1. `lib/dedupe.awk:6` — `  key = $2 "|" $3 "|" int($4 / 100)` — key is customer|day|dollars, not order id. Different orders of the same customer/day/dollar amount are merged; resubmissions carry the **same order id** (`lib/queue.sh:2-3`: "resubmits the order (same order id)").
   - northwind: `logs/worker.log:5515` `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5527` `submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1` → `logs/billing.log:685` `dedupe: dropped ORD-76315 as resubmission of ORD-76312` (both int(x/100)=12).
   - Other wrongful drops (different id dropped): billing.log:402 (ORD-75728 vs ORD-75166, fourthcoffee 355225 vs 355245), :714 (ORD-76402 vs ORD-75389, wernham), :725/:726 (ORD-76421 vs ORD-76117, vandelay — note 76421 also had a genuine resubmission). Of 691 dedupe lines, only these have differing ids.
2. `config/discounts.csv:4` — `Umbrella,15` (capitalised; other rows lowercase). Worker logs use `customer=umbrella` (e.g. worker.log:287). `lib/price.awk:13` — `  if ($2 in pct) $4 = int($4 * (100 - pct[$2]) / 100 + 0.5)` — exact-match lookup, so no discount.
3. `lib/validate.sh:7` — `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }` — rejects negatives. billing.log has validate warnings starting `logs/billing.log` `validate: line 96: bad amount -1300` (≈49 refunds; worker.log has 49 `amount=-` lines).
   - Refunds are logged differently: `logs/worker.log:287` `refund order=RFD-0001 customer=umbrella day=2026-12-04 amount=-1300 for=ORD-75072`.
   - `bin/replay.sh:5` — `awk '/ INFO  submit / {` — replay only takes `submit` lines, so re-running a night by hand also loses refunds.
4. 615 `timeout` lines in worker.log; they are `queue  timeout after 30s order=X, resubmitting` with same order id — red herring. docs/OPERATIONS.md says not to raise the timeout.

## Fixes (where they belong)
- `lib/dedupe.awk`: key on `$1` (order id) only.
- `lib/price.awk`: lowercase both the config key (`tolower(d[1])`) and lookup (`tolower($2)`); optionally also fix `config/discounts.csv:4` to `umbrella,15`. Prefer code fix so future CRM exports with caps don't break.
- `lib/validate.sh:7`: allow optional leading minus: `/^-?[0-9]+$/`. Check invoice.awk's `%02d` of `cents % 100` with negative totals (awk `%` on negatives gives negative remainder → e.g. `-0.-25`); only matters if a customer-day total is negative.
- `bin/replay.sh`: also match ` INFO  refund ` lines (order=RFD-..., amount negative) so replays include refunds.
- Refund dedupe: with order-id keying, refunds (RFD-ids) are unique; fine.

## Hypotheses / how to test
- Build orders: `sh bin/replay.sh logs/worker.log > /tmp/o.csv` (after replay fix), run `sh bin/nightly.sh /tmp/o.csv`; expect northwind 2026-12-04 to count both ORD-76312/76315, umbrella totals 15% lower, refunds reducing totals, and dedupe stderr only reporting same-id drops.

## Open questions
- Whether a refund should land on the invoice for the day field it carries (2026-12-04) — assumed yes, that's what the pipeline does.
- Negative-total formatting in invoice.awk (see above) — untested.

## Where to look first
lib/dedupe.awk, lib/price.awk, lib/validate.sh, bin/replay.sh.

## Not examined
logs/sync.log (warehouse sync noise, unrelated); lib/notify.sh (not in pipeline). Did not run nightly.sh end to end.
