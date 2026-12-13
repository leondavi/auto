# Python job queues compared (May 2025)

We tried four job queues for a medium-size Python shop. Short version:

| | quill | ferry | tandem | osprey | lark |
|---|---|---|---|---|---|
| License | MIT | Apache-2.0 | MIT | BSD-3 | MIT |
| Windows | yes | yes | yes | yes | yes |
| Max message | 8 MB | 2 MB | 512 KB | 4 MB | 10 MB |
| Telemetry | none | opt-in | on by default | none | none |
| Python 3.12 | yes | yes | no | coming soon | yes |
| Delayed jobs | yes | yes | yes | yes | yes |
| Releases | regular | regular | regular | slow | monthly |

**quill** is the easy pick: MIT, fast, no surprises. **tandem** loses points for its small message limit and telemetry that's on by default. **osprey** is solid if you already run Postgres.

*Prices, licenses and features as of May 2025.*
