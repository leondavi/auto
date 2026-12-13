# Findings: 2026-12-04 invoice faults

**Summary:** I found three separate bugs in the billing pipeline, and none of them is caused by the queue timeout. The timeouts make the worker resubmit orders. Those resubmissions are handled correctly when an order arrives again with the same order_id. The real bugs are a dedupe key that ignores order_id, a discount lookup that only matches exact case, and validation that rejects negative amounts, which is how refunds are sent. Do NOT raise the queue timeout.

## Observations

1. **Dedupe drops different orders (northwind).** `lib/dedupe.awk:6`
   `  key = $2 "|" $3 "|" int($4 / 100)`
   The key is customer, day and whole dollars. It does not use order_id. So two different orders from the same customer on the same day with the same dollar amount get merged into one.
   - `logs/billing.log:685` `dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   - worker.log: ORD-76312 northwind amount=1240, ORD-76315 northwind amount=1290. Both are $12, so they get the same key.
   - The same bug hits other customers too: billing.log:402 (fourthcoffee ORD-75728 vs ORD-75166, 355225 vs 355245), :714 (wernham ORD-76402 vs ORD-75389), :725-726 (vandelay ORD-76421 vs ORD-76117). In each pair the order ids differ and the amounts differ slightly.
   - Every real resubmission in the log has the same order_id on both sides (e.g. billing.log:54 `dropped ORD-75004 as resubmission of ORD-75004`). Keying on `$1` (order_id) alone handles all of them correctly.
   - The total is `logs/billing.log:768` `dedupe done kept=1496 dropped=604`. That matches the roughly 600 timeouts, so the resubmissions themselves are expected and harmless.

2. **Umbrella discount not applied.** `config/discounts.csv:4`
   `Umbrella,15`
   Orders use lowercase `umbrella` (worker.log:12). `lib/price.awk:12` `  if ($2 in pct) ...` does an exact, case-sensitive lookup, so umbrella gets no discount.
   - `logs/billing.log:802` `price  customer=umbrella orders=40 discount=none`
   - `logs/billing.log:841` `invoice umbrella 2026-12-04 orders=40 total=93982.97`
   - The CSV comment says the file comes "from the CRM export", so the bad case will probably come back on the next export. The more robust fix is to lowercase the customer name in price.awk: `pct[tolower(d[1])]` and `tolower($2) in pct`. Lowercasing the CSV row as well is fine.

3. **Refunds rejected by validation.** `lib/validate.sh:8`
   `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   Refunds arrive as negative amounts, and this check drops them all:
   - `logs/billing.log:2` `validate: line 96: bad amount -1300` and many more lines like it.
   - Fix: allow an optional leading minus, `/^-?[0-9]+$/`.
   - Check after the fix: `lib/invoice.awk:10` prints `int(cents/100)` and `cents % 100`. With a negative net total this gives broken output (e.g. -1250 prints as `-12.-50`). Handle the sign separately: take abs, then add a "-" prefix.
   - Check after the fix: `price.awk:12` uses `int(x + 0.5)`, which rounds negative amounts the wrong way. Decide whether discounts apply to refunds at all; if they do, round symmetrically.

## Hypotheses
- I have not proven that refunds should get the customer discount. It is probably correct, since the refund should match the discounted charge. Confirm with the user or docs/OPERATIONS.md.

## Open questions
- Whether a refund line ever reuses its original order's id. If it does, dedupe keyed only on order_id would drop the refund. Possible fix: key on order_id plus the amount's sign. I did not check the raw export, because it is not in the repo; I only have the logs.
- The worker.log timestamps for some submits are later than the 05:00 billing run. This is probably an artefact of the synthetic logs; I ignored it.

## Where to look first
- `lib/dedupe.awk:6`: change the key to `$1`.
- `lib/price.awk:8,12` (lowercase the names) and/or `config/discounts.csv:4`.
- `lib/validate.sh:8`: allow `-`. Then `lib/invoice.awk:10` for formatting negative totals.
- There is no test or repro script in the repo. To test, write a small orders.csv and run `sh bin/nightly.sh file.csv`. Include in it:
  - two northwind orders of 1240 and 1290,
  - an umbrella order,
  - a negative amount,
  - one order that appears twice with the same id.

## Not examined
- `lib/queue.sh`, `lib/notify.sh`, `bin/replay.sh`, `docs/OPERATIONS.md`: not needed, because all three faults are explained by the files above. `logs/sync.log` has no mention of umbrella, discounts or the CRM.
