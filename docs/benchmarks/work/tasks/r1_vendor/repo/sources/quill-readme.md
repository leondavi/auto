# quill

![license: MIT](https://img.shields.io/badge/license-MIT-blue)

A small, fast job queue for Python services.

## Why quill

- Workers acknowledge each message after handling it; a message that isn't acknowledged within its lease is delivered again, so quill gives at-least-once delivery.
- Messages up to 8 MB.
- Runs on Linux, macOS and Windows Server 2016 or later.
- Supports CPython 3.9 through 3.13.
- quill never phones home: there is no telemetry of any kind.
- TLS to the broker: pass `tls=True`.
- Delayed jobs: `q.enqueue(task, delay=60)` runs the job a minute later.
- Metrics are exported to StatsD; there is no Prometheus endpoint.

## Install

```
pip install quill-queue
```

## Quick start

```python
from quill import Queue
q = Queue("amqp://localhost")
@q.worker("emails")
def send(msg): ...
```

See the documentation site for configuration, the admin CLI and deployment guides.
