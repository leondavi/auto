# Findings

**Summary:** There are three separate code/config faults in the nightly pipeline (`bin/nightly.sh`: validate → dedupe → price → invoice). None of them is caused by the queue timeout. The ~600 timeouts only produce resubmissions with the same order id, and dedupe handles those correctly once it keys on the order id. Nothing has been changed yet.

## Observations
1. **Dedupe keys on the wrong field (northwind).** `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. The key is customer + day + whole dollars, not the order id. So two different orders from one customer on one day with the same dollar amount get merged. `lib/queue.sh:2` says resubmissions keep the "same order id". `logs/billing.log` shows real orders being dropped as "duplicates" of different ids, for example `dedupe: dropped ORD-76315 as resubmission of ORD-76312`, and also ORD-75728/75166, ORD-76402/75389 and ORD-76421/76117 (twice). Every other drop has matching ids, i.e. a real resubmission. Total: `dedupe done kept=1496 dropped=604`.
2. **The discount lookup is case-sensitive (umbrella).** `config/discounts.csv:4`: `Umbrella,15`. The orders use `umbrella`. `lib/price.awk:12` (`if ($2 in pct) ...`) does an exact match, and the log confirms it: `billing DEBUG price  customer=umbrella orders=40 discount=none`.
3. **Validate rejects refunds (negative amounts).** `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`. The log has 49 lines like `validate: line 96: bad amount -1300`. Lines 2150–2152 (`bad day 2026-12-4`, `empty id`, `bad amount 12.50`) are genuinely malformed and should still be rejected.
4. `lib/invoice.awk:10` prints the total with `int(cents/100)` and `cents % 100`. Once negative refunds get through, a negative total or remainder would print wrongly (e.g. `-0.-50`). That needs handling as well.

## Fix plan
- `lib/dedupe.awk`: use `key = $1` (the order id).
- Discounts: lowercase the customer when loading in `lib/price.awk` (`pct[tolower(d[1])]`) and compare with `tolower($2)`. Optionally also change the csv entry to `umbrella`. The code fix is more robust because the csv comes from a CRM export.
- `lib/validate.sh:8`: allow an optional minus sign: `/^-?[0-9]+$/`.
- `lib/invoice.awk`: format the total using the sign and the absolute value.
- Leave `QUEUE_TIMEOUT` in `lib/queue.sh:4` as it is.

## Hypotheses
- Which of the wrongly dropped orders belongs to northwind isn't shown in the log, because the drop line has no customer. Test: run `sh bin/nightly.sh <orders.csv>` before and after the fix and check that northwind's order count goes up.

## Open questions
- No orders.csv input is in the repo (only logs), so I couldn't reproduce end to end. `bin/replay.sh` may help; I haven't read it.
- Should refunds count toward `orders=`? I haven't checked this; see `docs/OPERATIONS.md`.

## Where to look first
`lib/dedupe.awk`, `lib/price.awk`, `config/discounts.csv`, `lib/validate.sh`, `lib/invoice.awk`.

## Not examined
`logs/worker.log` and `logs/sync.log` (timeouts and resubmissions, a red herring), `bin/replay.sh`, `lib/notify.sh`, `docs/OPERATIONS.md`, `README.md`.
