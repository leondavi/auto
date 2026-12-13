# osprey

Durable job queues backed by Postgres.

- BSD-3-Clause licensed.
- Runs on Linux and Windows Server 2019 or later.
- At-least-once: a job is retried if the worker dies before it marks the job done.
- Payloads up to 4 MB.
- Supports Python 3.8 to 3.11 (Python 3.12 support is planned).
- No telemetry.
