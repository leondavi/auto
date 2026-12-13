# lark

A friendly job queue for Python. Actively maintained, with releases every month.

- MIT license.
- Linux, macOS and Windows (Windows Server 2019, 2022 and 2025 are tested).
- Acknowledged delivery: an unacknowledged job is handed out again after its lease (at-least-once).
- Payloads up to 10 MB.
- Python 3.9 to 3.13.
- No telemetry, ever.
- TLS to the broker (`ssl=True`).
- Delayed jobs with `eta=`.
- Prometheus metrics on `/metrics`.
