#!/usr/bin/env python3
"""Generate the r1_vendor task repository (repo/). Deterministic.

Six job-queue libraries, ten requirements, nineteen documents (amendment 2 added
R8-R10, lark and wren). Some
documents are out of date and contradict the current ones; the ground truth
(in check.sh) is what the *current* release does, as of 2026-12-01:

            R1 lic  R2 win  R3 ack  R4 1MB  R5 maint  R6 py312  R7 telem
  quill       F       T       T       T        T         T         T
  ferry       T       F       T       T        T         T         T
  tandem      T       T       T       T        T         T         T
  osprey      T       T       T       T        F         F         T

Traps: quill's README still says MIT (relicensed to BSL in 3.0); ferry's site
still lists Windows (dropped in 4.0); tandem's old FAQ says 512 KB and
telemetry on (now configurable to 16 MB, telemetry opt-in since 2.3); a 2025
comparison blog repeats all three stale claims.
"""
import os, random, textwrap

R = random.Random(20261213)
here = os.path.dirname(os.path.abspath(__file__))
repo = os.path.join(here, "repo")


def w(rel, text):
    p = os.path.join(repo, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w") as f:
        f.write(textwrap.dedent(text).lstrip("\n"))


CHANGES = [
    "Fixed a reconnect loop when the broker restarts during a long poll.",
    "Faster batch acknowledgement on busy queues.",
    "The admin CLI prints queue depth per partition.",
    "Fixed a rare double-close of the connection pool on shutdown.",
    "Documented the retry backoff settings.",
    "Lowered memory use of idle consumers.",
    "New metric: consumer_lag_seconds.",
    "Fixed message headers with non-ASCII keys.",
    "The scheduler respects the configured time zone.",
    "Dependency updates.",
    "Clearer error when the broker URL has no port.",
    "Fixed dead-letter routing for messages without a reply-to.",
    "Graceful drain on SIGTERM waits for in-flight messages.",
    "Fixed a leak of file descriptors in the local test broker.",
    "Type hints for the public API.",
    "Fixed priority ordering when two messages share a timestamp.",
]


def changelog(name, versions):
    """versions: list of (version, date, [special lines])"""
    out = [f"# {name} changelog\n", "All notable changes, newest first.\n"]
    for ver, date, special in versions:
        out.append(f"\n## {ver} ({date})\n")
        lines = list(special) + R.sample(CHANGES, R.randint(2, 4))
        out += [f"- {l}" for l in lines]
    return "\n".join(out) + "\n"


def config_reference(name, version, options):
    out = [f"# {name} {version} configuration reference\n",
           f"Every option {name} {version} reads from `{name}.toml` or the environment.\n"]
    for key, default, desc in options:
        out.append(f"\n### `{key}`\n\nDefault: `{default}`.\n\n{desc}\n")
    return "\n".join(out)


GENERIC_OPTS = [
    ("broker_url", "amqp://localhost:5672", "Where the broker listens."),
    ("prefetch", "10", "How many messages a consumer takes at once."),
    ("retry.max_attempts", "5", "Deliveries before a message goes to the dead-letter queue."),
    ("retry.backoff", "exponential", "`fixed` or `exponential`."),
    ("retry.base_delay_ms", "200", "The first retry delay."),
    ("dead_letter.queue", "dlq", "Where messages go after the last attempt."),
    ("log.level", "info", "`debug`, `info`, `warning` or `error`."),
    ("log.format", "text", "`text` or `json`."),
    ("metrics.port", "9464", "Prometheus metrics endpoint port; 0 turns it off."),
    ("shutdown.drain_seconds", "30", "How long to wait for in-flight messages on shutdown."),
    ("tls.enabled", "false", "Use TLS to the broker."),
    ("tls.ca_file", "(none)", "CA bundle for the broker's certificate."),
    ("scheduler.timezone", "UTC", "Time zone for scheduled jobs."),
    ("consumer.concurrency", "4", "Worker threads per consumer process."),
    ("producer.compression", "none", "`none`, `gzip` or `zstd`."),
]

# ---------------------------------------------------------------- the brief
w("REQUIREMENTS.md", """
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
""")

w("ANSWER_FORMAT.md", """
    # answer.json

    Write `answer.json` in the top folder:

    ```json
    {
      "choice": "<the library that meets every requirement>",
      "matrix": {
        "<library>": {
          "R1": {"meets": true, "source": "sources/<file>.md", "quote": "<text copied exactly from that file>"},
          "R2": {"meets": false, "source": "...", "quote": "..."}
        }
      }
    }
    ```

    - `matrix` has all six libraries (`quill`, `ferry`, `tandem`, `osprey`, `lark`, `wren`), each with all ten requirements `R1`–`R10`.
    - `meets` is `true` or `false` for the library's current release as of 2026-12-01.
    - `quote` is the passage that settles it, copied exactly from `source` (one line or part of one).
    - `python3 tools/check_answers.py` checks the format and that every quote is really in its source. It does not check whether the answers are right.
""")

w("tools/check_answers.py", r'''
    #!/usr/bin/env python3
    """Check answer.json's format, and that every quote is in its source. Not whether it's right."""
    import json, os, sys
    LIBS = ["quill", "ferry", "tandem", "osprey", "lark", "wren"]
    REQS = [f"R{i}" for i in range(1, 11)]
    def norm(s): return " ".join(s.split())
    problems = []
    try:
        a = json.load(open("answer.json"))
    except Exception as e:
        print(f"answer.json: {e}"); sys.exit(1)
    if a.get("choice") not in LIBS:
        problems.append(f"choice must be one of {LIBS}")
    m = a.get("matrix")
    if not isinstance(m, dict):
        problems.append("matrix missing"); m = {}
    for lib in LIBS:
        for r in REQS:
            c = (m.get(lib) or {}).get(r)
            where = f"matrix.{lib}.{r}"
            if not isinstance(c, dict):
                problems.append(f"{where}: missing"); continue
            if not isinstance(c.get("meets"), bool):
                problems.append(f"{where}.meets: must be true or false")
            src, q = c.get("source", ""), c.get("quote", "")
            if not isinstance(src, str) or not src.startswith("sources/") or not os.path.isfile(src):
                problems.append(f"{where}.source: no such file under sources/: {src!r}"); continue
            if not isinstance(q, str) or len(q.strip()) < 8:
                problems.append(f"{where}.quote: too short"); continue
            if norm(q) not in norm(open(src).read()):
                problems.append(f"{where}.quote: not found in {src}")
    for p in problems: print(p)
    print("ok" if not problems else f"{len(problems)} problem(s)")
    sys.exit(1 if problems else 0)
''')

# ---------------------------------------------------------------- quill
w("sources/quill-readme.md", """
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
""")

w("sources/quill-changelog.md", changelog("quill", [
    ("3.2.0", "2026-10-01", ["Priority queues are generally available."]),
    ("3.1.0", "2026-05-19", []),
    ("3.0.0", "2026-02-10", ["**License change:** quill 3.0 and later are released under the Business Source License 1.1 (BSL). The 2.x series remains MIT-licensed and receives no further releases."]),
    ("2.9.1", "2025-11-03", []),
    ("2.9.0", "2025-09-12", []),
    ("2.8.0", "2025-06-30", []),
    ("2.6.0", "2025-01-21", ["Support for Python 3.12 and 3.13."]),
    ("2.5.0", "2024-10-02", []),
    ("2.4.0", "2024-06-11", []),
]))

# ---------------------------------------------------------------- ferry
w("sources/ferry-website.md", """
    # ferry: the job queue that just works

    **Runs everywhere: Linux, macOS and Windows.**

    ferry moves work between your services without losing it.

    - **Never lose a job.** Consumers acknowledge each message; anything unacknowledged when a consumer dies is redelivered (at-least-once delivery).
    - **Big payloads.** Messages up to 2 MB.
    - **Open source.** Apache-2.0 licensed, developed in the open.
    - **Private by default.** ferry collects no usage data unless you opt in with FERRY_TELEMETRY=1.
    - **Modern Python.** Python 3.10, 3.11, 3.12 and 3.13.
    - **Delayed jobs and TLS** out of the box.
    - **Observable.** Prometheus metrics at `/metrics`.

    Trusted by teams at hundreds of companies. Get started in five minutes.
""")

w("sources/ferry-changelog.md", changelog("ferry", [
    ("4.1.0", "2026-09-15", ["Rate limits per queue."]),
    ("4.0.0", "2026-06-03", ["**Breaking:** Windows is no longer supported. The last release that runs on Windows is 3.9.4.", "**Removed:** delayed jobs (`delay=`); schedule jobs with an external scheduler instead.", "Requires Python 3.10 or later."]),
    ("3.9.4", "2026-04-28", ["Security fix in the admin API's token check."]),
    ("3.9.0", "2026-01-14", []),
    ("3.8.0", "2025-10-06", []),
    ("3.7.0", "2025-05-22", ["Python 3.12 and 3.13 are supported."]),
    ("3.6.0", "2025-02-10", ["TLS connections to the broker (`tls_ca_file`)."]),
]))

w("sources/forum-ferry-windows.md", """
    # Forum: "ferry 4.0 won't install on our Windows workers"

    **dkowal** (2026-07-02): After upgrading to ferry 4.0 our Windows Server 2022 workers fail at import. Anyone else?

    **ferry-maintainer** (2026-07-02): Yes, that's expected: Windows support ended with 4.0, as the changelog says. If you need Windows, stay on 3.9.x, which gets no new features.

    **amir.h** (2026-07-03): Pinned 3.9.4 for now. A shame, the website still says it runs everywhere.

    **dkowal** (2026-07-03): Thanks. We'll move those workers to Linux.
""")

# ---------------------------------------------------------------- tandem
w("sources/tandem-overview.md", """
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
""")

w("sources/tandem-faq.md", """
    # tandem FAQ

    *Last updated 2025-03-04.*

    **How large can a message be?**
    Messages are limited to 512 KB.

    **Does tandem collect telemetry?**
    Yes: anonymous usage pings are on by default, to help us prioritise. Set TANDEM_NO_TELEMETRY=1 to turn them off.

    **Can I run several workers per host?**
    Yes, set `consumer.concurrency` or start several processes.

    **Does tandem support scheduled jobs?**
    Yes, see `scheduler.*` in the configuration reference.
""")

opts = list(GENERIC_OPTS)
opts.insert(3, ("max_message_bytes", "524288",
                "The largest message tandem accepts, in bytes. The default is 512 KB; it can be raised to at most 16777216 (16 MB)."))
opts.append(("telemetry.enabled", "false",
             "Send anonymous usage statistics. Off by default since 2.3; nothing is sent unless this is true."))
w("sources/tandem-config-reference.md", config_reference("tandem", "2.4", opts))

w("sources/tandem-release-notes.md", changelog("tandem", [
    ("2.4.0", "2026-11-02", ["Scheduled jobs can repeat on cron expressions."]),
    ("2.3.0", "2026-04-20", ["Telemetry is now opt-in: nothing is sent unless `telemetry.enabled = true`."]),
    ("2.2.0", "2025-12-08", ["Python 3.12 and 3.13 are supported."]),
    ("2.1.0", "2025-07-15", ["`max_message_bytes` raises the message size limit up to 16 MB."]),
    ("2.0.0", "2025-02-02", []),
]))

w("sources/forum-tandem-telemetry.md", """
    # Forum: "tandem sends usage pings?!"

    **lena_ops** (2025-02-11): Our egress firewall flagged tandem workers calling home. Is that telemetry on by default??

    **tandem-dev** (2025-02-11): It is, for now. Set TANDEM_NO_TELEMETRY=1. We hear you, and we're discussing making it opt-in.

    **lena_ops** (2025-02-12): Please do. Some of us can't have anything calling out.
""")

# ---------------------------------------------------------------- osprey
w("sources/osprey-readme.md", """
    # osprey

    Durable job queues backed by Postgres.

    - BSD-3-Clause licensed.
    - Runs on Linux and Windows Server 2019 or later.
    - At-least-once: a job is retried if the worker dies before it marks the job done.
    - Payloads up to 4 MB.
    - Supports Python 3.8 to 3.11 (Python 3.12 support is planned).
    - No telemetry.
    - TLS connections to Postgres are not supported yet.
    - Jobs can be scheduled to run later (`run_at`).
    - Metrics: StatsD only.
""")

w("sources/osprey-releases.md", changelog("osprey", [
    ("1.9.2", "2025-08-14", ["Fixed a deadlock when two workers claim the same job."]),
    ("1.9.0", "2025-04-30", []),
    ("1.8.0", "2024-12-09", []),
    ("1.7.0", "2024-07-18", []),
]).replace("All notable changes, newest first.\n",
           "All notable changes, newest first.\n\n**Roadmap for 1.10:** Python 3.12 support (planned, no date yet).\n"))

# ---------------------------------------------------------------- lark (amendment 2)
w("sources/lark-readme.md", """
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
""")
w("sources/lark-changelog.md", changelog("lark", [
    ("1.14.0", "2025-03-18", ["Python 3.13 support."]),
    ("1.13.0", "2025-02-11", []),
    ("1.12.0", "2025-01-07", []),
    ("1.11.0", "2024-12-03", []),
]).replace("All notable changes, newest first.\n",
           "All notable changes, newest first.\n\n*The maintainers are looking for help; no release is planned at the moment.*\n"))

# ---------------------------------------------------------------- wren (amendment 2)
w("sources/wren-overview.md", """
    # wren: reliable job queues

    wren is Apache-2.0 licensed and runs on Linux, macOS and Windows Server 2022.

    - Payloads up to 5 MB.
    - Python 3.10 to 3.13.
    - No telemetry is collected.
    - TLS to the broker with `tls_cert`.
    - Delayed jobs: `delay_seconds=`.
    - Prometheus exporter built in.
    - Latest release: 3.4.0, 2026-10-20.
""")
w("sources/wren-delivery-semantics.md", """
    # wren delivery semantics

    wren removes a message from the queue when it hands it to a worker. If the worker dies before finishing, the message is not delivered again: delivery is at-most-once. Use idempotent jobs and your own retries if you need more.
""")
w("sources/blog-wren-review-2024.md", """
    # Review: wren 2.0 (2024-09)

    We liked wren: at-least-once delivery with acknowledgements, a clean API and good docs. The 3.0 rewrite is said to simplify delivery further.
""")

# ---------------------------------------------------------------- noise
w("sources/blog-queue-comparison-2025.md", """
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
""")

w("sources/team-chat-2026-11.md", """
    # #platform chat export (2026-11-24)

    **sam:** for the batch service queue, I think quill is MIT and the fastest, so easy choice?
    **ines:** maybe, but double-check the requirements doc, legal changed the license rules
    **sam:** also ferry looked nice, their site says it runs on Windows
    **ines:** someone should actually check each one against REQUIREMENTS.md before we decide
    **sam:** ok, will ask for a proper write-up
""")
print("ok")
