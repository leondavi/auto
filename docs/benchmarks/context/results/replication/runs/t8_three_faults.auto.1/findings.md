# Findings: 2026-12-04 invoices

**Summary:** All three complaints have separate causes in the code or config, and none of them is the queue timeout. Dedupe uses the wrong key, so real orders get dropped (northwind). The discount config has a case mismatch (umbrella). Validate rejects negative amounts (refunds). One fix in each of `lib/dedupe.awk`, `config/discounts.csv` (or `lib/price.awk`) and `lib/validate.sh`. Also, `bin/replay.sh` does not pick up refunds. I changed no files and did not run the pipeline.

## Observations

1. **Dedupe key is customer|day|whole dollars, not order id.** `lib/dedupe.awk:6`:
   `  key = $2 "|" $3 "|" int($4 / 100)`
   The README says resubmissions keep the same order id (`lib/queue.sh` header and `docs/OPERATIONS.md` agree). Two different orders from one customer on one day with the same dollar amount get merged. Evidence is in `logs/billing.log:685`:
   `2026-12-05T05:05:29Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   In `logs/worker.log:5515` and `:5527` these are two distinct northwind orders: `amount=1240` and `amount=1290` (both 12 dollars). Other wrongly dropped orders (the ids differ): billing.log:402 (fourthcoffee ORD-75728 vs ORD-75166), :714 (wernham ORD-76402 vs ORD-75389), :725 and :726 (vandelay ORD-76421, sent twice, vs ORD-76117). So more than northwind was under-billed: fourthcoffee, wernham and vandelay too. Every other "dropped" line has matching ids, so those were real resubmissions.
   Fix: key on `$1` (the order id).

2. **The discount config uses "Umbrella" but orders use "umbrella".** `config/discounts.csv:4`:
   `Umbrella,15`
   `lib/price.awk:13` does an exact match: `  if ($2 in pct) $4 = int($4 * (100 - pct[$2]) / 100 + 0.5)`. The log confirms it, `logs/billing.log:802`:
   `2026-12-05T05:06:18Z billing DEBUG price  customer=umbrella orders=40 discount=none`
   Fix: lowercase the CSV entry, or (more robust) lowercase the key in price.awk with `tolower(d[1])` / `tolower($2)`. Both is fine. The file has no CRLF (checked with `cat -vet`).

3. **Validate rejects negative amounts, so every refund is dropped.** `lib/validate.sh:9`:
   `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   The README says refunds are negative `RFD-…` lines. `logs/billing.log` has 50 "bad amount" warnings, e.g. line 2: `2026-12-05T05:00:01Z billing WARN  validate: line 96: bad amount -1300` (this is RFD-0001, umbrella, in worker.log:287).
   Fix: `/^-?[0-9]+$/`. Then check `lib/invoice.awk:11`: `cents % 100` and `int(cents/100)` print wrongly for a negative total (e.g. -5.-50), and `n[k]++` counts refunds as orders. That only matters if a customer-day total goes negative, so it is low priority.

4. **`bin/replay.sh` only extracts submit lines.** `bin/replay.sh:5`: `awk '/ INFO  submit / {`
   Refunds are logged as `INFO  refund order=RFD-…` (worker.log:287, 49 refund lines in total). So the documented re-run procedure (OPERATIONS.md) drops refunds before validate even sees them. Last night's real input did contain them (validate saw them). Fix replay.sh to match `/ INFO  (submit|refund) /` so a re-run of the night includes refunds. Note: the refund lines also have a `for=` field, which is fine.

5. **The timeouts are a red herring.** 615 lines contain "timeout" in worker.log (e.g. line 13: `... WARN  queue  timeout after 30s order=ORD-75004, resubmitting (attempt 2/3)`). Resubmissions keep the same order id, so keying dedupe on `$1` handles them. `lib/queue.sh` needs no change.

## Hypotheses
- Every cause above is confirmed directly from code and logs. To test after fixing: `sh bin/replay.sh logs/worker.log > /tmp/o.csv && sh bin/nightly.sh /tmp/o.csv`. Expect northwind orders=43 (was 42 in billing.log:830), umbrella with 15% off, refunds lowering totals, and no "dropped X as resubmission of Y" lines where X≠Y.
- The 49 refund lines vs 50 "bad amount" warnings: one refund may have been resubmitted after a timeout. Once validate allows negatives, dedupe on the order id should drop the extra one. Not verified.

## Open questions
- Should a refund count in `orders=` on the invoice? invoice.awk counts every line.
- Should discounts apply to refunds? price.awk would discount them too, which is consistent if the original order was discounted.
- Can a dedupe key of only `$1` miss legitimate same-id lines? Per the README, no.

## Where to look first
- `lib/dedupe.awk:6` (northwind and the other merged orders)
- `config/discounts.csv:4` and `lib/price.awk:9,13` (umbrella)
- `lib/validate.sh:9` (refunds), then `bin/replay.sh:5` and `lib/invoice.awk:11`

## Not examined
- `logs/sync.log`: it is unrelated to the three complaints.
- `lib/notify.sh`: it only prints.
- I did not run nightly.sh/replay.sh. The causes were clear from the code and logs.
