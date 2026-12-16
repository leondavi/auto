# Findings: 2026-12-04 invoice faults

**Summary:** All three complaints are pipeline bugs. Queue timeouts are not the cause. Fixes belong in `lib/dedupe.awk`, `lib/price.awk` (or `config/discounts.csv`), and `lib/validate.sh`. Do not touch `lib/queue.sh`. Nothing has been changed yet.

## Observations
1. **Dedupe key ignores the order id.** `lib/dedupe.awk:6`: `  key = $2 "|" $3 "|" int($4 / 100)`. This treats two different orders as duplicates if they have the same customer, the same day and the same whole-dollar amount. The comment at `lib/dedupe.awk:2` says resubmissions keep the **same order id** (`lib/queue.sh:2`: "resubmits the order (same order id)").
   - northwind: `logs/billing.log:685`: `2026-12-05T05:05:29Z billing INFO  dedupe: dropped ORD-76315 as resubmission of ORD-76312`. The worker log shows two distinct orders: `logs/worker.log:5515` `... submit order=ORD-76312 customer=northwind day=2026-12-04 amount=1240 attempt=1` and `logs/worker.log:5527` `... submit order=ORD-76315 customer=northwind day=2026-12-04 amount=1290 attempt=1`. Both amounts fall in the same dollar bucket (12).
   - Other wrong drops of the same kind: `logs/billing.log:402` (ORD-75728 vs ORD-75166, fourthcoffee, 355225 vs 355245), `:714` (ORD-76402 vs ORD-75389), `:725` and `:726` (ORD-76421 vs ORD-76117). Of 604 dedupe drops, these 5 lines are the only ones where the dropped id differs from the kept id.
   - Fix: key on the order id (`$1`).
2. **Discount lookup is case-sensitive.** `config/discounts.csv:4`: `Umbrella,15`, while orders use `customer=umbrella`. `lib/price.awk:8` `    pct[d[1]] = d[2]` and `:12` `  if ($2 in pct) ...` compare exactly. Evidence: `logs/billing.log:802`: `2026-12-05T05:06:18Z billing DEBUG price  customer=umbrella orders=40 discount=none`.
   - Fix: lowercase both sides in price.awk with `tolower`, which also protects against future CRM exports. Optionally also fix the CSV.
3. **Refunds are rejected by validate.** `lib/validate.sh:8`: `  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 ...` rejects negative amounts. Evidence: `logs/billing.log:2`: `2026-12-05T05:00:01Z billing WARN  validate: line 96: bad amount -1300`, followed by many more (one for each refund). Refunds look like this in the worker log: `logs/worker.log:287` `... INFO  refund order=RFD-0001 customer=umbrella day=2026-12-04 amount=-1300 for=ORD-75072` (49 refund lines).
   - Fix: allow an optional `-`, i.e. `/^-?[0-9]+$/`.
4. **Replay ignores refund lines.** `bin/replay.sh:5` only matches `/ INFO  submit /`. A replay of the night (`docs/OPERATIONS.md:17`) would therefore not include the refund lines at all. Billing in production evidently did receive them (finding 3). To reproduce the night, replay.sh needs to match ` refund ` as well.
5. **Timeouts are not the cause.** Repeated submits with the same id (e.g. `logs/worker.log:141`/`:143`, ORD-75036 attempt=1/2) are dropped correctly, and `docs/OPERATIONS.md:8` calls them harmless. Raising the timeout would not fix any of the three faults.

## Hypotheses
- If dedupe keys on `$1`, northwind's orders=42 (`logs/billing.log:830`) should become 43. To test: run `sh bin/replay.sh logs/worker.log > orders.csv` (inside the repo folder), then `sh bin/nightly.sh orders.csv`.
- The other wrongly dropped orders (fourthcoffee etc.) are also under-billed today, but nobody has complained about them yet.
- Once refunds pass validate, negative cents in `lib/invoice.awk:10` (`int(cents/100)`, `cents % 100`) would format wrongly for a negative total, e.g. `-0.-50`. This only matters if a customer/day total goes negative. Check it.

## Open questions
- Should refunds keyed by `RFD-` ids ever be deduped? With the fix in finding 1 they dedupe by id, which is fine.
- Should the discount be applied to refunds? Refunds probably already reflect the price paid, so the discount may need to be skipped for them. Check with the people who own the requirement.

## Where to look first
`lib/dedupe.awk:6`, `lib/price.awk:8,12`, `config/discounts.csv:4`, `lib/validate.sh:8`, `bin/replay.sh:5`, `lib/invoice.awk:10`.

## Not examined
`logs/sync.log` (not relevant to the faults), `lib/notify.sh`. I did not run the pipeline end to end.
