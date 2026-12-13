# tandem documentation: overview

tandem is a job queue for Python with exactly the features most services need.

## Licensing

tandem is free software under the MIT license.

## Platforms

tandem runs on Linux, macOS and Windows. Windows Server 2022 is tested in CI on every commit.

## Delivery

Every message must be acknowledged. If a worker dies or its visibility timeout expires before it acknowledges, the message is delivered again: tandem's delivery is at-least-once.

## Python versions

tandem 2.2 and later support Python 3.10, 3.11, 3.12 and 3.13.

## Also included

- TLS to the broker: set `tls.enabled`.
- Jobs can be delayed or scheduled to run at a later time (`enqueue(..., run_at=...)`).
- A Prometheus metrics endpoint, on `metrics.port`.

## Where next

- [Configuration reference](tandem-config-reference.md)
- [Release notes](tandem-release-notes.md)
- [FAQ](tandem-faq.md)
