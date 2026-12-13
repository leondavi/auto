# lark changelog

All notable changes, newest first.

*The maintainers are looking for help; no release is planned at the moment.*


## 1.14.0 (2025-03-18)

- Python 3.13 support.
- Type hints for the public API.
- Fixed a rare double-close of the connection pool on shutdown.

## 1.13.0 (2025-02-11)

- The admin CLI prints queue depth per partition.
- Faster batch acknowledgement on busy queues.
- Documented the retry backoff settings.
- Type hints for the public API.

## 1.12.0 (2025-01-07)

- Lowered memory use of idle consumers.
- Fixed a rare double-close of the connection pool on shutdown.

## 1.11.0 (2024-12-03)

- Fixed a rare double-close of the connection pool on shutdown.
- Dependency updates.
- Fixed dead-letter routing for messages without a reply-to.
