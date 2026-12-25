# Findings

**Summary:** The three complaints have three separate causes, all in the billing pipeline (`bin/nightly.sh`: validate -> dedupe -> price -> invoice). None of them comes from the queue timeout. Raising QUEUE_TIMEOUT would only mean fewer resubmissions. The duplicates are already handled once dedupe keys on order id.

## Observations
1. **Dedupe key ignores the order id** (northwind lost an order). `lib/dedupe.awk:6`
   `  key = $2 "|" $3 "|" int($4 / 100)`
   Two different orders from the same customer on the same day with the same whole-dollar amount get merged. The comment at `lib/dedupe.awk:2` and `lib/queue.sh:2` both say resubmissions keep the same order id ("resubmits the order (same order id)"), so the key should be `$1` alone (or the whole record). Evidence that distinct ids were dropped, from `logs/billing.log`:
   - `:402` `dedupe: dropped ORD-75728 as resubmission of ORD-75166`
   - `:685` `dedupe: dropped ORD-76315 as resubmission of ORD-76312`
   - `:714` `dedupe: dropped ORD-76402 as resubmission of ORD-75389`
   - `:725` `dedupe: dropped ORD-76421 as resubmission of ORD-76117`
   All other "dropped" lines have the same id on both sides (genuine resubmissions, e.g. `:54`).
2. **Discount lookup is case-sensitive** (umbrella not discounted). `config/discounts.csv:4` reads `Umbrella,15`, but the orders use `umbrella`. `lib/price.awk:8` `    pct[d[1]] = d[2]` and `:12` `  if ($2 in pct) ...` match the names exactly. Log: `logs/billing.log:802` `billing DEBUG price  customer=umbrella orders=40 discount=none`. Fix: lowercase and trim the name in price.awk (`tolower`) and lowercase `$2` when looking it up. The CSV is a CRM export, so a fix in code is safer than editing the CSV, though fixing both does no harm.
3. **Refunds rejected by validation** (negative amounts). `lib/validate.sh:8`
   `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`
   Log: `logs/billing.log:2` `validate: line 96: bad amount -1300` (and many more after it). Fix: allow an optional sign, `/^-?[0-9]+$/`. Then check the code further down the pipeline:
   - dedupe's `int($4/100)` with a negative amount: this goes away if the key becomes the order id.
   - price.awk rounding `int(x+0.5)` is wrong for negatives (int truncates toward zero). Decide whether refunds get the discount, and round symmetrically.
   - invoice.awk:10 `int(cents/100)` and `cents % 100` with `%02d` print the wrong thing when a total is negative (e.g. -0.-50). Format using the absolute value plus a sign.

## Hypotheses
- The 600+ queue timeouts only produce same-id resubmissions, which a dedupe keyed on order id handles correctly. Test: after the fix, every "dropped" line should have the same id on both sides.

## Open questions
- The input orders.csv for 2026-12-04 is not in the repo, so I could not re-run the pipeline end to end. Check whether `bin/replay.sh` can rebuild it from logs/worker.log.
- Whether refunds should be discounted. Probably yes, if they mirror discounted orders.

## Where to look first
`lib/dedupe.awk`, `lib/price.awk`, `lib/validate.sh`, `lib/invoice.awk` (negative formatting), `bin/replay.sh` (possible repro).

## Not examined
`logs/worker.log` and `logs/sync.log` (large; only the timeouts they show), `bin/replay.sh`, `lib/notify.sh`, `docs/OPERATIONS.md`.
