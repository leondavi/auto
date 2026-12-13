# Requirements for the batch service's job queue library

Decided by the platform team. Check them as of **2026-12-01**, against the
library's **current release**.

| Id | Requirement |
|---|---|
| R1 | The current release is under an OSI-approved permissive license: MIT, Apache-2.0 or BSD. |
| R2 | The current release runs on Windows Server 2022 (our batch hosts). |
| R3 | At-least-once delivery: a message is delivered again if the worker dies before acknowledging it. |
| R4 | Messages of at least 1 MB can be sent (by configuration if need be). |
| R5 | Maintained: at least one release in the 12 months before 2026-12-01. |
| R6 | Supports Python 3.12. |
| R7 | Sends no telemetry by default. |
| R8 | The client can connect to its broker over TLS. |
| R9 | Delayed jobs: a job can be scheduled to run later. |
| R10 | Exposes Prometheus metrics. |
