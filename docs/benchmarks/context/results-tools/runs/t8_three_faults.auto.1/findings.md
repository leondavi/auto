# Findings

**Summary:** I found the cause of all three complaints, and none of them is the queue timeout. Each one is a bug in the billing pipeline (`bin/nightly.sh` → validate → dedupe → price → invoice). I changed no files and did not run the pipeline, because the orders CSV (`queue-export-2026-12-04.csv`) is not in the repo.

## Observations

1. **Dedupe treats different orders as duplicates (northwind).** `lib/dedupe.awk:6`
   `  key = $2 "|" $3 "|" int($4 / 100)`
   The key is customer + day + whole-dollar amount. It should be the order id. Resubmissions keep the same order id (`lib/queue.sh:2` "resubmits the order (same order id)"), so `$1` alone is the right key.
   Evidence in `logs/billing.log`: 691 dedupe drops in total. In 5 of them the two ids differ, e.g.
   `dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   `logs/worker.log` shows these are two separate northwind orders, $12.40 and $12.90, both made on 2026-12-04:
   `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   `submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   Other wrong drops: ORD-75728 vs ORD-75166 (fourthcoffee, 355225 vs 355245), ORD-76402 vs ORD-75389, and ORD-76421 vs ORD-76117 (dropped twice).

2. **Discount name has the wrong case (umbrella).** `config/discounts.csv:4`
   `Umbrella,15`
   The orders use `umbrella`. The lookup at `lib/price.awk:12` is an exact, case-sensitive match:
   `  if ($2 in pct) $4 = int($4 * (100 - pct[$2]) / 100 + 0.5)`
   The billing log confirms it: `billing DEBUG price  customer=umbrella orders=40 discount=none`.
   Fix: change the CSV to `umbrella,15` (the file comes from a CRM export, so the case may come back), and also make price.awk compare names in lowercase (`tolower` on both sides).

3. **Validation throws refunds away.** `lib/validate.sh:8`
   `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   Negative amounts (refunds) are rejected. The log shows many lines like `billing WARN  validate: line 96: bad amount -1300`.
   Fix: change the pattern to `/^-?[0-9]+$/`.
   Follow-on checks after that change:
   - `invoice.awk:10` prints a negative total wrong: `int()` and `%` with `%02d` give output like `-3.-50`. It needs sign handling (print the sign, then format the absolute value).
   - price.awk rounds with `+0.5`, which is off for negative amounts. Round the absolute value instead.
   - dedupe by `$1` only works if each refund has its own order id. I did not check this.

4. **The queue timeouts are a symptom.** `logs/sync.log` keeps warning, e.g.
   `sync   WARN  order queue latency 36077ms (threshold 30000ms), sync is holding 62 locks`
   The timeouts come from the inventory sync holding locks. They lead to resubmissions with the same id, and once dedupe keys on the id those are dropped correctly. Leave `QUEUE_TIMEOUT` (`lib/queue.sh:4`) at 30, as ops was told.

## Hypotheses
- Lock contention from sync causes the latency (from the sync.log warnings). This is outside the billing code. It is not needed to fix the three complaints.

## Open questions
- Do refunds carry their own order id, or the original order's id? If they reuse the original id, keying dedupe on `$1` alone would drop them, and the key would need to be `$1` plus the sign of the amount.
- Is there a test or repro? There is no `repro.sh` in the repo. `bin/replay.sh` might be one; I did not read it.

## Where to look first
- `lib/dedupe.awk:6`: change the key to `$1`.
- `config/discounts.csv:4` and `lib/price.awk:8,12`: fix the case.
- `lib/validate.sh:8`, then `lib/invoice.awk:10` and `lib/price.awk:12` for negative amounts.

## Not examined
- `bin/replay.sh`, `lib/notify.sh`, `docs/OPERATIONS.md`, `README.md`: not needed to find the causes.
