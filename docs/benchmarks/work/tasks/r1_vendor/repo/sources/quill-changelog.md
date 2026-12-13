# quill changelog

All notable changes, newest first.


## 3.2.0 (2026-10-01)

- Priority queues are generally available.
- Fixed dead-letter routing for messages without a reply-to.
- Documented the retry backoff settings.
- The scheduler respects the configured time zone.

## 3.1.0 (2026-05-19)

- Type hints for the public API.
- Fixed a leak of file descriptors in the local test broker.
- Dependency updates.

## 3.0.0 (2026-02-10)

- **License change:** quill 3.0 and later are released under the Business Source License 1.1 (BSL). The 2.x series remains MIT-licensed and receives no further releases.
- Fixed a reconnect loop when the broker restarts during a long poll.
- Lowered memory use of idle consumers.

## 2.9.1 (2025-11-03)

- Clearer error when the broker URL has no port.
- Graceful drain on SIGTERM waits for in-flight messages.

## 2.9.0 (2025-09-12)

- Fixed a rare double-close of the connection pool on shutdown.
- Fixed a reconnect loop when the broker restarts during a long poll.
- Type hints for the public API.
- Fixed a leak of file descriptors in the local test broker.

## 2.8.0 (2025-06-30)

- New metric: consumer_lag_seconds.
- Lowered memory use of idle consumers.

## 2.6.0 (2025-01-21)

- Support for Python 3.12 and 3.13.
- Faster batch acknowledgement on busy queues.
- Documented the retry backoff settings.
- Graceful drain on SIGTERM waits for in-flight messages.
- Dependency updates.

## 2.5.0 (2024-10-02)

- Documented the retry backoff settings.
- Fixed a reconnect loop when the broker restarts during a long poll.

## 2.4.0 (2024-06-11)

- Fixed a leak of file descriptors in the local test broker.
- Faster batch acknowledgement on busy queues.
- Lowered memory use of idle consumers.
- Type hints for the public API.
