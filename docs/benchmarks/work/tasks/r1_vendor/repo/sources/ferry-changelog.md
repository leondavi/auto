# ferry changelog

All notable changes, newest first.


## 4.1.0 (2026-09-15)

- Rate limits per queue.
- Fixed a rare double-close of the connection pool on shutdown.
- Fixed a reconnect loop when the broker restarts during a long poll.

## 4.0.0 (2026-06-03)

- **Breaking:** Windows is no longer supported. The last release that runs on Windows is 3.9.4.
- **Removed:** delayed jobs (`delay=`); schedule jobs with an external scheduler instead.
- Requires Python 3.10 or later.
- New metric: consumer_lag_seconds.
- Fixed priority ordering when two messages share a timestamp.
- Fixed a rare double-close of the connection pool on shutdown.
- The scheduler respects the configured time zone.

## 3.9.4 (2026-04-28)

- Security fix in the admin API's token check.
- Fixed a reconnect loop when the broker restarts during a long poll.
- Graceful drain on SIGTERM waits for in-flight messages.

## 3.9.0 (2026-01-14)

- Graceful drain on SIGTERM waits for in-flight messages.
- Documented the retry backoff settings.

## 3.8.0 (2025-10-06)

- The scheduler respects the configured time zone.
- Fixed priority ordering when two messages share a timestamp.
- Dependency updates.

## 3.7.0 (2025-05-22)

- Python 3.12 and 3.13 are supported.
- Fixed a reconnect loop when the broker restarts during a long poll.
- Type hints for the public API.

## 3.6.0 (2025-02-10)

- TLS connections to the broker (`tls_ca_file`).
- Fixed a reconnect loop when the broker restarts during a long poll.
- Fixed a leak of file descriptors in the local test broker.
