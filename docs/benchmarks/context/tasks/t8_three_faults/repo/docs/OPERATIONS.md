# Operations notes

## Queue timeouts

The order queue is slow at night while the warehouse sync runs. The worker
waits `QUEUE_TIMEOUT` seconds (lib/queue.sh, default 30) for an
acknowledgement, then resubmits the order with the same order id. Most nights
show a few thousand timeouts; they are noisy but harmless, because the
pipeline drops resubmissions (lib/dedupe.awk) before billing.

Raising the timeout makes the worker slower to notice a dead queue, and in
2025 a 120 s timeout made the night run overrun into the morning. Don't raise
it without talking to the platform team.

## Re-running a night

    sh bin/replay.sh logs/worker.log > /tmp/orders.csv
    sh bin/nightly.sh /tmp/orders.csv

## Logs

- `logs/worker.log`: the queue worker (picks, timeouts, submissions)
- `logs/billing.log`: the billing run (validate, dedupe, invoice)
- `logs/sync.log`: the warehouse sync that runs at the same time
