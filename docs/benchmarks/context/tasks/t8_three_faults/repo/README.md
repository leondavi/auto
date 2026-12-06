# billing

Nightly invoicing for the order queue.

    sh bin/nightly.sh <orders.csv>

`orders.csv` has one line per submission: `order_id,customer,day,amount_cents`.
Refunds are submitted like orders, with a negative amount (`RFD-…` ids).
The queue worker resubmits an order when the queue times out, so the same order
id can arrive more than once; the pipeline must bill every order exactly once.

Pipeline: `lib/validate.sh` (drop malformed lines) -> `lib/dedupe.awk` (drop
resubmissions) -> `lib/price.awk` (customer discounts) -> `lib/invoice.awk`
(one line per customer and day). Queue settings are in `lib/queue.sh`, see
`docs/OPERATIONS.md`. Last night's logs are in `logs/`.
