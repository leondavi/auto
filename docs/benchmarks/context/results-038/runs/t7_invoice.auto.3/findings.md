# Findings: missing orders on 2026-12-04 invoices

**Summary:** Proven root cause: `lib/dedupe.awk` keys resubmissions on customer|day|whole-dollar amount, not on order id. So two distinct orders from the same customer on the same day whose amounts fall in the same dollar get merged into one, and one is dropped. Queue timeouts only produce same-id resubmissions, which are harmless once dedupe keys on order id. Fix belongs in `lib/dedupe.awk:6`. Do not raise the queue timeout.

## Observations
1. `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key leaves out the order id (`$1`), and it rounds the amount down to whole dollars.
2. `lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`. So a real resubmission always has the same order id, and `$1` is the right key.
3. The northwind case. `logs/worker.log:5491`: `2026-12-05T07:16:12Z worker[3] INFO  submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1`. Also `logs/worker.log:5505`: `2026-12-05T07:17:40Z worker[1] INFO  submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both have int(amount/100)=12, so the keys collide.
4. `logs/billing.log:653`: `2026-12-05T05:04:50Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. This is the wrongful drop.
5. An awk count over billing.log found 7 "dropped X as resubmission of Y" lines where X != Y, so 7 orders were wrongly dropped. Examples: `logs/billing.log:402` (ORD-75833 vs ORD-75587), `:474`, `:528`, `:653`, `:705` (ORD-76432 vs ORD-76166). All the other drops are same-id resubmissions, which is correct. Example: `logs/billing.log:5`: `... dedupe: dropped ORD-75004 as resubmission of ORD-75004`.
6. Pipeline: `bin/nightly.sh:8-12` runs validate.sh, then dedupe.awk, then price.awk, then invoice.awk, then sort.

## Hypotheses
- The fix is to key on the order id only: `key = $1`. An alternative is the full `$1|$2|$3|$4` with the exact amount. Either way the 7 distinct orders survive, and timeout resubmissions are still dropped. To test, build an orders CSV with ORD-76312/1240 and ORD-76315/1290 for northwind 2026-12-04, plus a duplicated row of one id. Run `sh bin/nightly.sh file.csv`. You should get orders=2 and a total covering both.

## Open questions
- Could a resubmission ever arrive with a changed amount? The comment says it keeps the same order id, so keying on `$1` alone is safest.
- I did not check whether `bin/replay.sh` can re-bill 2026-12-04 for the affected customers.

## Where to look first
- `lib/dedupe.awk` (the bug, line 6).
- `bin/replay.sh` and `docs/OPERATIONS.md`, to see how to re-run or correct last night's invoices.

## Not examined
- `lib/price.awk`, `lib/invoice.awk`, `lib/validate.sh`, `lib/notify.sh`, `config/discounts.csv`, and `logs/sync.log`. The cause was proven without them.
- I did not list the customer of each of the other 6 wrongful drops. Run `awk '/dedupe: dropped/ && $6 != $10' logs/billing.log` to list them, then look up the ids in worker.log.
