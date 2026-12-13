# wren delivery semantics

wren removes a message from the queue when it hands it to a worker. If the worker dies before finishing, the message is not delivered again: delivery is at-most-once. Use idempotent jobs and your own retries if you need more.
