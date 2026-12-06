# Findings

- **Summary:** All three complaints have separate code/config causes. None of them is the queue timeout. Resubmissions are a normal, expected event (README:9-10), and dedupe should handle them by order id. Do not change `lib/queue.sh`.

## Observations
1. **northwind order lost: dedupe uses the wrong key.** `lib/dedupe.awk:6` `  key = $2 "|" $3 "|" int($4 / 100)` builds the key from customer, day and whole dollars, not from order id. Two different small orders from the same customer on the same day with the same dollar amount collide. Example: `logs/billing.log:685` `dedupe: dropped ORD-76315 as resubmission of ORD-76312`. The worker log shows these are distinct orders: `logs/worker.log:5515` `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5527` `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Other false drops are at billing.log:402, 714, 725 and 726 (these may be other customers). **Fix:** key on `$1` (order_id).
2. **umbrella discount: case mismatch in config.** `config/discounts.csv:4` `Umbrella,15` is capitalised, but orders use `umbrella` (`logs/billing.log:802` `price  customer=umbrella orders=40 discount=none`). `lib/price.awk:8` `    pct[d[1]] = d[2]` and `:12` `  if ($2 in pct)` compare the names exactly. **Fix:** lowercase the config entry, or also lowercase the names in price.awk (more robust, because the CRM export produced the capital).
3. **Refunds dropped by validate.** `lib/validate.sh:8` `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }` rejects negative amounts, but README:8 says refunds have a negative amount. Billing.log has 50 lines like `logs/billing.log:2` `billing WARN  validate: line 96: bad amount -1300`. **Fix:** allow an optional `-` (`/^-?[0-9]+$/`).
4. **Possible follow-on bug in invoice.awk.** Once refunds get through, `lib/invoice.awk:10` `... int(cents[k] / 100), cents[k] % 100` gives wrong output for a negative or fractional total (for example `%02d` of a negative remainder). It also counts refunds in `orders=`. Check this after fix 3.
5. The 615 timeout lines in worker.log only lead to resubmissions with the same order id. Once dedupe keys on order id, those are handled correctly.

## Hypotheses
- Fixing the dedupe key also removes the false drops for other customers. To test: `sh bin/replay.sh logs/worker.log > /tmp/o.csv; sh bin/nightly.sh /tmp/o.csv` before and after the fix, and compare northwind's orders count with the number of distinct ORD ids in worker.log.

## Open questions
- Should refunds count in `orders=`? Should a refund be tied to the original order's day? README does not say.

## Where to look first
`lib/dedupe.awk:6`, `config/discounts.csv:4` / `lib/price.awk`, `lib/validate.sh:8`, then `lib/invoice.awk:10`.

## Not examined
`lib/notify.sh`, `docs/OPERATIONS.md`, `logs/sync.log`: these do not seem relevant to the three complaints. I did not run the full pipeline end to end.
