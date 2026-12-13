# osprey changelog

All notable changes, newest first.

**Roadmap for 1.10:** Python 3.12 support (planned, no date yet).


## 1.9.2 (2025-08-14)

- Fixed a deadlock when two workers claim the same job.
- Fixed dead-letter routing for messages without a reply-to.
- Dependency updates.
- Graceful drain on SIGTERM waits for in-flight messages.

## 1.9.0 (2025-04-30)

- Fixed priority ordering when two messages share a timestamp.
- Fixed dead-letter routing for messages without a reply-to.
- Lowered memory use of idle consumers.

## 1.8.0 (2024-12-09)

- Fixed dead-letter routing for messages without a reply-to.
- Faster batch acknowledgement on busy queues.
- Type hints for the public API.

## 1.7.0 (2024-07-18)

- Type hints for the public API.
- Fixed a leak of file descriptors in the local test broker.
