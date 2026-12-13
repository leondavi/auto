# Findings

**Summary:** The three complaints come from three separate bugs in the billing pipeline (`bin/nightly.sh`: validate → dedupe → price → invoice). The queue timeouts are not one of them. A timeout makes the worker resubmit with the *same* order_id, and deduping on order_id handles that. Raising the timeout fixes none of the three.

## Observations

1. **Dedupe uses the wrong key (northwind under-billed).** `lib/dedupe.awk:6`:
   `  key = $2 "|" $3 "|" int($4 / 100)`
   The key is customer + day + whole dollars, not order_id. So two different orders from the same customer on the same day, both in the same dollar bucket, are merged into one.
   Evidence: `logs/worker.log` contains
   `submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and
   `submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1` (both have int(amount/100)=12).
   `logs/billing.log:685`: `2026-12-05T05:05:29Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   Real resubmissions repeat the same id: `logs/billing.log:54`: `dedupe: dropped ORD-75004 as resubmission of ORD-75004`.
   **Fix:** set `key = $1`, the order_id. The comment at `lib/dedupe.awk:1-2` says resubmissions are the same order.

2. **Discount lookup is case-sensitive (umbrella not discounted).** `config/discounts.csv:4`: `Umbrella,15`. The orders use lowercase, e.g. `logs/worker.log:12`: `submit order=ORD-75004 customer=umbrella ...`. `lib/price.awk:8`: `    pct[d[1]] = d[2]`. `lib/price.awk:12`: `  if ($2 in pct) ...`. The key "Umbrella" never matches "umbrella".
   **Fix:** lowercase both sides in price.awk (`pct[tolower(d[1])]`, `tolower($2) in pct`), because the CSV is a "CRM export" (line 1) and could be overwritten. Fixing the CSV row as well is fine. Trimming whitespace and `\r` would also be sensible.

3. **Validation rejects refunds.** `lib/validate.sh:8`:
   `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   Refunds have negative amounts, e.g. `logs/worker.log:287`: `refund order=RFD-0001 customer=umbrella day=2026-12-04 amount=-1300 for=ORD-75072`. All of them are dropped: `logs/billing.log:2`: `billing WARN  validate: line 96: bad amount -1300` (and many more lines after it).
   **Fix:** allow an optional minus sign: `/^-?[0-9]+$/`.

4. **Follow-on problem once refunds pass validation:** `lib/invoice.awk:10` formats the total as `int(cents/100)` and `cents % 100` with `%02d`. If a customer/day total is negative (e.g. -1300 → int=-13, %=0 is fine; but -1250 → "-12.-50"), the output is malformed. The next agent should format the sign separately (absolute value plus a sign). The refund's dedupe key and discount also need a decision. With key=$1 the RFD ids are unique, so that is fine. price.awk would discount the refund too, which is arguably correct because the refund is for a discounted order.

## Hypotheses
- The timeouts (`logs/worker.log`, attempt=2/3 lines) only generate same-id resubmissions. Once dedupe keys on order_id they are harmless. Not raising the timeout is fine.

## Open questions
- Should refunds be discounted? `RFD-0001` refunds umbrella order `ORD-75072`. If the refund amount is already the net figure, applying the discount again would under-refund. I could not find a spec. Check `docs/OPERATIONS.md` / `README.md`.
- Is there a test or replay harness (`bin/replay.sh`)? I did not run it. The input CSV (`queue-export-2026-12-04.csv`) is not in the repo.

## Where to look first
- `lib/dedupe.awk:6`, `lib/price.awk:8,12`, `lib/validate.sh:8`, `lib/invoice.awk:10`.

## Not examined
- `lib/queue.sh`, `lib/notify.sh`, `bin/replay.sh`, `logs/sync.log`, `docs/OPERATIONS.md`: I did not read them closely. queue.sh contains no "timeout" string.
