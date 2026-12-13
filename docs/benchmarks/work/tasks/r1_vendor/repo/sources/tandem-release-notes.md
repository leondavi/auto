# tandem changelog

All notable changes, newest first.


## 2.4.0 (2026-11-02)

- Scheduled jobs can repeat on cron expressions.
- The admin CLI prints queue depth per partition.
- Lowered memory use of idle consumers.
- Faster batch acknowledgement on busy queues.

## 2.3.0 (2026-04-20)

- Telemetry is now opt-in: nothing is sent unless `telemetry.enabled = true`.
- The admin CLI prints queue depth per partition.
- New metric: consumer_lag_seconds.
- Graceful drain on SIGTERM waits for in-flight messages.

## 2.2.0 (2025-12-08)

- Python 3.12 and 3.13 are supported.
- Documented the retry backoff settings.
- The scheduler respects the configured time zone.

## 2.1.0 (2025-07-15)

- `max_message_bytes` raises the message size limit up to 16 MB.
- Faster batch acknowledgement on busy queues.
- Documented the retry backoff settings.
- Fixed message headers with non-ASCII keys.

## 2.0.0 (2025-02-02)

- Fixed message headers with non-ASCII keys.
- New metric: consumer_lag_seconds.
- Fixed dead-letter routing for messages without a reply-to.
