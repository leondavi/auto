# Findings

**Summary:** All three faults are in the billing pipeline (`bin/nightly.sh` → validate → dedupe → price → invoice), not the queue. The queue timeouts only cause resubmissions that keep the **same order id**, and dedupe deals with those badly. No files were changed.

## Observations

1. **northwind missing order: dedupe keys on customer+day+whole dollars, not order id.**
   - `lib/dedupe.awk:6` `  key = $2 "|" $3 "|" int($4 / 100)`
   - `lib/queue.sh:2-3` says resubmits use the same id: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`
   - `logs/billing.log:685` `2026-12-05T05:05:29Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   - worker.log:5515 `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and worker.log:5527 `submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. These are two separate orders (12.40 and 12.90, so both have int($4/100)=12).
   - The same bug wrongly dropped other customers' orders too: billing.log:402 (ORD-75728 vs ORD-75166, fourthcoffee), :714 (ORD-76402 vs ORD-75389, wernham), :725-726 (ORD-76421 vs ORD-76117, vandelay). In every other drop line the two ids are the same, which is a real resubmission.
   - **Fix:** key on `$1` (the order id) only.

2. **umbrella discount not applied: the customer name's case doesn't match.**
   - `config/discounts.csv:4` `Umbrella,15`. The orders use `umbrella` (billing.log:802 `customer=umbrella orders=40 discount=none`).
   - `lib/price.awk:8` `    pct[d[1]] = d[2]` and `lib/price.awk:12` `  if ($2 in pct) ...` do an exact, case-sensitive match.
   - **Fix:** normalise the case in price.awk (`tolower` on both the key and the lookup). This is better than only editing the CSV, because the CSV comes from a CRM export (`discounts.csv:1`). You could also lowercase the CSV entry. Consider trimming whitespace/CR as well.

3. **Refunds dropped: validate rejects negative amounts.**
   - `lib/validate.sh:8` `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   - billing.log:2 onward: `billing WARN  validate: line 96: bad amount -1300` (many lines like this, all negative).
   - **Fix:** allow an optional leading minus: `/^-?[0-9]+$/`.
   - **Follow-on risk:** `lib/invoice.awk:10` formats with `int(cents[k] / 100), cents[k] % 100`. A negative total, or one between -1 and 0, prints wrongly (for example -50 cents gives `0.-50`). Handle the sign separately: print the sign, then abs/100 and abs%100. dedupe.awk:6 also uses $4, but that goes away once the key is the order id.

4. **Queue timeouts are not a cause.** Resubmits keep the same id (queue.sh:2), so dedupe by id handles them. Do not change `QUEUE_TIMEOUT` (`lib/queue.sh:4`).

## Hypotheses
- No orders file is in the repo, so I could not run the pipeline end to end. Test by building a small CSV: two northwind orders of 1240 and 1290; an umbrella order; a refund of -1300; a duplicate line with the same id. Then run `sh bin/nightly.sh test.csv`.

## Open questions
- Should a refund for a customer with a discount also be discounted? With the current price.awk it would be, which is probably right (it mirrors the original sale).
- Are there other case/whitespace variants in the CRM CSV? Only Umbrella was seen.

## Where to look first
- `lib/dedupe.awk:6`, `lib/price.awk:5-12`, `lib/validate.sh:8`, `lib/invoice.awk:10`.

## Not examined
- `logs/sync.log`, `lib/notify.sh`, `bin/replay.sh`, `docs/OPERATIONS.md`: not needed to explain the three faults.
