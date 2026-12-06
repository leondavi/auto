# Queue worker settings (sourced). The worker gives up waiting for the
# queue after QUEUE_TIMEOUT seconds and resubmits the order (same order id),
# at most QUEUE_RETRIES times.
QUEUE_TIMEOUT=${QUEUE_TIMEOUT:-30}
QUEUE_RETRIES=${QUEUE_RETRIES:-3}
QUEUE_BATCH=${QUEUE_BATCH:-50}
export QUEUE_TIMEOUT QUEUE_RETRIES QUEUE_BATCH
