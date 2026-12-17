# Findings

**Summary:** The dedupe step's key is wrong. It treats two different orders from the same customer on the same day as one order when their amounts round down to the same whole unit. The fix belongs in `lib/dedupe.awk`: key on order_id. The queue timeout is not the cause. Resubmissions keep the same order_id, so keying on order_id removes them correctly.

## Observations
1. `lib/dedupe.awk:6` — `  key = $2 "|" $3 "|" int($4 / 100)` — the key is customer|day|amount truncated to whole units. order_id (`$1`) is not part of it.
2. `lib/dedupe.awk:11` — `  seen[key] = $1`. When a key repeats, the later line is dropped as a "resubmission" (line 8–9).
3. The northwind case: `logs/worker.log:5491` — `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5505` — `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both give int(amount/100)=12, so they get the same key and ORD-76315 is dropped. These are the "two small orders".
4. Resubmissions keep the same order_id. For example, `logs/worker.log:259` and `:261` are both `order=ORD-75063 ... amount=26327` (attempt=1, attempt=2). Deduping on order_id alone is therefore enough.
5. Pipeline: `bin/nightly.sh:8-12`. The order is validate → dedupe.awk → price.awk → invoice.awk → sort.

## Hypotheses
- Fix: change line 6 to `key = $1` (order_id). You could also keep customer/day in the key, but never the truncated amount. Test: two orders with different ids, the same customer and day, and amounts 1240 and 1290 should both be billed. Rows with the same id repeated should be billed once. Run `sh bin/nightly.sh <csv>`; if `repro.sh` exists, use it.
- Timeouts only cause resubmissions. Those are handled correctly once the key is order_id, so raising the timeout would only hide the problem.

## Open questions
- I did not check whether `lib/validate.sh` or `lib/queue.sh` also drop or alter rows.
- I did not check whether `bin/replay.sh` uses dedupe.

## Where to look first
- `lib/dedupe.awk` (the cause), then `bin/nightly.sh` (to see how it is called).

## Not examined
- price.awk, invoice.awk, notify.sh, sync.log, billing.log (other than the northwind line at billing.log:760), docs/OPERATIONS.md. I skipped them because the cause showed up directly in dedupe.awk.
