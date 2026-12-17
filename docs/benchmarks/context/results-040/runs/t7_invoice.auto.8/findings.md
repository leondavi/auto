# Findings: missing orders on 2026-12-04 invoices

**Summary:** The cause is the dedupe key in `lib/dedupe.awk`, not the queue timeout. The key is customer + day + whole dollars (`int(amount/100)`), not the order id. So two *different* orders from one customer on one day with the same dollar amount get merged, and one is dropped. The fix belongs in `lib/dedupe.awk:6`: key on the order id (`$1`), since the worker resubmits with the same order id. Leave QUEUE_TIMEOUT alone.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key leaves out order_id ($1).
2. `lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`. Resubmissions keep the same id, so `$1` is enough to recognise them.
3. The northwind case. These are two distinct orders, and each was acked once:
   - `logs/worker.log:5491`: `2026-12-05T07:16:12Z worker[3] INFO  submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`
   - `logs/worker.log:5505`: `2026-12-05T07:17:40Z worker[1] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`
   - `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. Both amounts give int(x/100)=12.
4. All of the other wrong drops, where the dropped id differs from the kept id (found with an awk scan of billing.log):
   - `logs/billing.log:402`: `dedupe: dropped ORD-75833 as resubmission of ORD-75587`
   - `logs/billing.log:474`: `dedupe: dropped ORD-75970 as resubmission of ORD-75631`
   - `logs/billing.log:528`: `dedupe: dropped ORD-76084 as resubmission of ORD-76062`
   - `logs/billing.log:705`: `dedupe: dropped ORD-76432 as resubmission of ORD-76166`
   - `logs/billing.log:733-734`: `dedupe: dropped ORD-76487 as resubmission of ORD-75092` (twice: ORD-76487 was itself resubmitted, and both copies matched the key of the older order)
   - `logs/billing.log:737`: `2026-12-05T05:05:21Z billing INFO  dedupe done kept=1494 dropped=620`
   All the other drops (about 613) have the same id on both sides, so they are real timeout resubmissions and dropping them is correct. The ~600 timeouts are the noise that hides these few wrong drops. Raising the timeout would only make the wrong drops rarer.
5. Pipeline: `bin/nightly.sh:9`: `  | awk -f "$here/lib/dedupe.awk" \`. It runs after validate.sh and before pricing.

## Hypotheses
- Proposed fix (not tested): `key = $1` in dedupe.awk. To check it, build an orders CSV that has (a) the same id repeated 2–3 times and (b) two different ids with the same customer, day and dollar amount. Run `sh bin/nightly.sh <csv>`. Expect each id billed exactly once. `bin/replay.sh` might help with replaying the logs.

## Open questions
- Can the order id be reused across days or customers? If so, use `$1 "|" $2 "|" $3`.
- Whether a `repro.sh` or a test harness exists. I didn't find one in the repo.

## Where to look first
- `lib/dedupe.awk` (the bug).
- `bin/replay.sh`, to rebuild an orders.csv from the logs for verification (not read).

## Not examined
- `lib/validate.sh`, `price.awk`, `invoice.awk`, `notify.sh`, `logs/sync.log`, `docs/OPERATIONS.md`, `config/discounts.csv`. The drops are fully explained by dedupe, so I didn't open these.
