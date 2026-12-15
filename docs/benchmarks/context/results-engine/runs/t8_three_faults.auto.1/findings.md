# Findings: t8 three faults

**Summary:** All three complaints come from separate bugs in the billing pipeline. None of them is caused by queue timeouts, so QUEUE_TIMEOUT (`lib/queue.sh:4`) should stay as it is. The fixes go in `lib/dedupe.awk`, `config/discounts.csv` and/or `lib/price.awk`, and `lib/validate.sh`. Possibly `bin/replay.sh` too. Nothing has been changed yet.

## Observations

1. **Dedupe matches on the wrong key (northwind billed once for two orders).**
   `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`
   It keys on customer, day and whole-dollar amount. It should key on the order id. Resubmissions keep the same order id (`lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`).
   The two northwind orders were 12.40 and 12.90, so both got the same key:
   - `logs/worker.log:5515`: `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - `logs/worker.log:5527`: `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   The same bug hit another customer: `logs/billing.log:402`: `... dedupe: dropped ORD-75728 as resubmission of ORD-75166`. Those are two different fourthcoffee orders, amounts 355245 and 355225 (`logs/worker.log:668`, `:3065`).
   Fix: `key = $1`. Retries share an id (for example ORD-75004 attempts 1 and 2 at `logs/worker.log:12`, `:14`), so they will still be removed.

2. **Umbrella discount never applied because of letter case.**
   `config/discounts.csv:4`: `Umbrella,15`. The orders use lowercase `customer=umbrella` (`logs/worker.log:12`).
   `lib/price.awk:12`: `  if ($2 in pct) $4 = int($4 * (100 - pct[$2]) / 100 + 0.5)` compares exactly, so the case must match.
   Fix: lowercase the name when loading in price.awk (`pct[tolower(d[1])]`, look up `tolower($2)`). Optionally also correct the CSV. The CSV is a CRM export (`config/discounts.csv:1`), so fixing price.awk is the more robust choice.

3. **Every refund is rejected by validate.**
   `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   Refunds have negative amounts (`logs/worker.log:287`: `... refund order=RFD-0001 customer=umbrella day=2026-12-04 amount=-1300 for=ORD-75072`). Each one is dropped:
   `logs/billing.log:2`: `2026-12-05T05:00:01Z billing WARN  validate: line 96: bad amount -1300` (and many more after it).
   Fix: accept `/^-?[0-9]+$/`.
   Check afterwards: `lib/invoice.awk:10` uses `int(cents/100)` and `cents%100`. A negative total would print badly, e.g. -1300 prints as `-13.00` but -1250 as `-12.-50`. Also decide whether price.awk should discount a refund (it currently would, which is arguably correct for refunding a discounted order).

4. **Timeouts are a symptom, not the cause.** `logs/sync.log:4`: `... WARN  order queue latency 36077ms (threshold 30000ms), sync is holding 62 locks`. The latency comes from the sync job holding locks. Resubmissions keep the same order id, so once dedupe uses the id they cannot cause double billing.

## Hypotheses
- `bin/replay.sh:5` only matches `/ INFO  submit /`, so a rebuilt orders.csv has no refund lines. The billing log shows refunds did reach validate in production, so this is not what broke production. It will matter for anyone reproducing the night with replay.sh. Suggest also matching ` INFO  refund `.

## Open questions
- I could not tell which input file produced billing.log. There is no orders.csv in the repo. To test end to end: `sh bin/replay.sh logs/worker.log` (needs redirecting into the work dir), then `sh bin/nightly.sh` on that file.
- How refunds should be discounted and how negative totals should be formatted is a business decision.

## Where to look first
`lib/dedupe.awk:6`, `lib/price.awk:8,12`, `config/discounts.csv:4`, `lib/validate.sh:8`, `lib/invoice.awk:10`, `bin/replay.sh:5`.

## Not examined
`lib/notify.sh`, `docs/OPERATIONS.md`, the README, and most of the sync.log contents (not related to billing). I did not run the pipeline end to end.
