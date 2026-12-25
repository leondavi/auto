# Findings

**Summary:** I found three separate bugs in the pipeline `bin/nightly.sh` (validate → dedupe → price → invoice), one per complaint. The queue timeouts are not the cause of any of them, so QUEUE_TIMEOUT (`lib/queue.sh:4`) should stay as it is.

## Observations
1. **northwind order lost: dedupe uses the wrong key.** `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. It treats two orders as the same if they have the same customer, the same day and the same whole-dollar amount. It ignores the order id. A resubmission keeps its order id (`lib/queue.sh:2`: `# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),`), so the key should be `$1`. The log shows different orders dropped as "resubmissions" of each other, e.g. `logs/billing.log:402`: `2026-12-05T05:03:20Z billing INFO  dedupe: dropped ORD-75728 as resubmission of ORD-75166`. Other cases are at lines 685, 714, 725 and 726. I did not check which of these belong to northwind.
2. **umbrella discount not applied: name case doesn't match.** `config/discounts.csv:4`: `Umbrella,15`. The orders use the lowercase name `umbrella`. `lib/price.awk:12`: `  if ($2 in pct) $4 = int($4 * (100 - pct[$2]) / 100 + 0.5)` matches names exactly, case included. The log confirms it, `logs/billing.log:802`: `... price  customer=umbrella orders=40 discount=none`. Fix: compare names in lower case in price.awk (`tolower`), which is the more robust option because the CSV comes from a CRM export. Fixing the CSV as well is optional.
3. **Refunds dropped: validate rejects negative amounts.** `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }`. The log shows refunds being rejected, `logs/billing.log:2`: `2026-12-05T05:00:01Z billing WARN  validate: line 96: bad amount -1300` (more at lines 3–16 and after). Fix: allow an optional minus sign, `/^-?[0-9]+$/`. invoice.awk then needs a check: with a negative total, `int(c/100)` and `c%100` give output like `-12.-50`. Print the absolute value with a sign instead.

## Hypotheses
- The 600+ queue timeouts cause resubmissions with the same order id. These are harmless once dedupe keys on the order id. Test: after the fix, the `dedupe: dropped X as resubmission of Y` lines should only show X == Y.

## Open questions
- No orders CSV was found in the repo, and I did not run the pipeline. You may need to write a small test CSV yourself (see `bin/replay.sh` and `README.md`).
- Should a refund's own order id be counted in `orders=`? I didn't decide this.

## Where to look first
`lib/dedupe.awk:6`, `lib/price.awk:8,12`, `lib/validate.sh:8`, `lib/invoice.awk:10` (negative totals).

## Not examined
The contents of `logs/worker.log` and `logs/sync.log` (the timeouts are a red herring), `lib/notify.sh`, `bin/replay.sh`, `docs/OPERATIONS.md`.
