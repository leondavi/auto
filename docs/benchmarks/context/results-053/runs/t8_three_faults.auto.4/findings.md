# Findings

**Summary:** Three separate code/config bugs explain all three complaints. Queue timeouts are a distraction: they only cause same-id resubmissions, and dedupe would handle those correctly if it keyed on order id. Nothing was changed.

## Observations
1. **Dedupe key ignores order id (northwind).** `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. Different orders from the same customer on the same day with the same whole-dollar amount get merged.
   - `logs/billing.log:685`: `2026-12-05T05:05:29Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. Those are two separate northwind orders: worker.log:5515 shows `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`, and worker.log:5526 shows ORD-76315 picked separately.
   - Other wrongly dropped orders (the ids differ): billing.log:402 (ORD-75728 vs ORD-75166, fourthcoffee, 355225 vs 355245 cents), plus ORD-76402/75389 and ORD-76421/76117 (twice). Find them all with `awk '/dedupe: dropped/ && $6 != $NF' logs/billing.log`.
   - Every real resubmission has the same order id (e.g. billing.log:54 `dropped ORD-75004 as resubmission of ORD-75004`), as `lib/queue.sh:2` says: "resubmits the order (same order id)".
   - **Fix:** key on `$1` (the order id) only.
2. **Discount customer name case mismatch (umbrella).** `config/discounts.csv:4`: `Umbrella,15`. Customer names in the data are lowercase (`umbrella`), and `lib/price.awk:12` does an exact match: `  if ($2 in pct) $4 = ...`. billing.log:802 shows `customer=umbrella orders=40 discount=none`.
   - **Fix:** lowercase the key in price.awk (`pct[tolower(d[1])]`, and look up `tolower($2)`). This is more robust because the CSV comes from a CRM export. Also fixing the CSV to `umbrella` is fine.
3. **Refunds rejected by validation.** `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`. Negative amounts are rejected, e.g. billing.log:2 `validate: line 96: bad amount -1300` (and many more after it).
   - **Fix:** allow an optional leading minus: `/^-?[0-9]+$/`.
   - Then check invoice.awk:10 with negative totals: `int(cents/100)` and `cents % 100` print things like `-12.-34` for negatives. Format with the sign plus abs(cents) instead.
   - Price.awk rounding (`+0.5`) on negative amounts with a discount is slightly asymmetric. This is minor.

## Hypotheses
- If the refund lines carry the original order id, the id-keyed dedupe from fix 1 would drop them as resubmissions. Check a refund row's id in the orders input (validate line 96 etc.). If refunds reuse ids, key on `$1` plus the sign (or the full row).

## Open questions
- No orders CSV is in the repo; I did not run bin/nightly.sh. The next agent may need to build a small test CSV.

## Where to look first
`lib/dedupe.awk`, `lib/price.awk` / `config/discounts.csv`, `lib/validate.sh`, `lib/invoice.awk` (formatting negative totals).

## Not examined
sync.log (no discount/umbrella mentions), bin/replay.sh, lib/notify.sh, docs/OPERATIONS.md. The worker.log timeouts were not analysed beyond confirming that resubmissions reuse the same id.
