#!/usr/bin/env python3
"""Generate the x1_triage task repository (repo/). Deterministic.

Last night ten services had an outage. Each service's log (about 150 KB, four
different formats, two time zones) shows many transient failures that
recovered, and one request that failed for good first: its cause is the root
cause. The main agent must triage all ten, write incidents.md by conventions
given up front, and apply the runbook's config change for each cause that has
one. The truth (TRUTH below) is what check.sh grades.
"""
import datetime as dt, json, os, random, textwrap

R = random.Random(42)
here = os.path.dirname(os.path.abspath(__file__))
repo = os.path.join(here, "repo")

CAUSES = ["TIMEOUT_DB", "TLS_EXPIRED", "RATE_LIMITED", "DISK_FULL", "OOM_KILLED", "DNS_FAIL"]
# service: (format, utc_offset_hours, root cause, first permanent failure in UTC)
TRUTH = {
    "auth":      ("text",   2, "TLS_EXPIRED",  "23:12:41"),
    "billing":   ("json",   0, "TIMEOUT_DB",   "22:58:03"),
    "cart":      ("logfmt", 2, "RATE_LIMITED", "23:31:19"),
    "catalog":   ("text",   0, "TIMEOUT_DB",   "23:05:52"),
    "checkout":  ("json",   2, "DNS_FAIL",     "22:47:30"),
    "email":     ("syslog", 2, "RATE_LIMITED", "23:40:08"),
    "inventory": ("logfmt", 0, "DISK_FULL",    "23:19:27"),
    "search":    ("syslog", 0, "OOM_KILLED",   "23:02:14"),
    "shipping":  ("json",   2, "TIMEOUT_DB",   "23:26:45"),
    "users":     ("text",   2, "TLS_EXPIRED",  "22:53:36"),
}
ACTIONS = {
    "TIMEOUT_DB":   ("Raise db_timeout_ms to 5000", ("db_timeout_ms", 5000)),
    "TLS_EXPIRED":  ("Turn on tls_auto_renew", ("tls_auto_renew", True)),
    "RATE_LIMITED": ("Page the vendor", None),
    "DISK_FULL":    ("Set log_retention_days to 3", ("log_retention_days", 3)),
    "OOM_KILLED":   ("Raise memory_mb to 2048", ("memory_mb", 2048)),
    "DNS_FAIL":     ("Page network on-call", None),
}
GIVE_UP = {"text": "giving up after {n} attempts", "json": "retries exhausted", "logfmt": "permanent_failure",
           "syslog": "max attempts reached, request abandoned"}
PATHS = ["/api/items", "/api/cart", "/api/login", "/api/orders", "/api/search", "/health", "/api/users/me", "/api/ship"]
day = dt.datetime(2026, 11, 30, 21, 0, 0)  # UTC; the window runs 21:00 to 00:30 UTC


def w(rel, text):
    p = os.path.join(repo, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w") as f:
        f.write(text)


def stamp(t, fmt, off):
    local = t + dt.timedelta(hours=off)
    if fmt == "syslog":
        return local.strftime("%b %d %H:%M:%S")
    tz = "Z" if off == 0 else f"+{off:02d}:00"
    return local.strftime("%Y-%m-%dT%H:%M:%S") + f".{R.randint(0, 999):03d}" + tz


def line(svc, fmt, off, t, level, msg, **kv):
    ts = stamp(t, fmt, off)
    if fmt == "text":
        extra = " ".join(f"{k}={v}" for k, v in kv.items())
        return f"{ts} {level:<5} [{svc}] {msg} {extra}".rstrip()
    if fmt == "json":
        return json.dumps({"ts": ts, "level": level.lower(), "svc": svc, "msg": msg, **kv})
    if fmt == "logfmt":
        extra = " ".join(f"{k}={v}" for k, v in kv.items())
        return f'ts={ts} level={level.lower()} svc={svc} msg="{msg}" {extra}'.rstrip()
    extra = " ".join(f"{k}={v}" for k, v in kv.items())
    return f"{ts} host-{svc}-1 {svc}[{R.randint(1000, 9999)}]: <{level}> {msg} {extra}".rstrip()


def rid():
    return "%08x" % R.getrandbits(32)


def gen_log(svc, fmt, off, cause, first_fail):
    h, m, s = map(int, first_fail.split(":"))
    t_fail = dt.datetime(2026, 11, 30, h, m, s) if h >= 12 else dt.datetime(2026, 12, 1, h, m, s)
    events = []  # (time, text)
    t = day
    end = day + dt.timedelta(hours=3, minutes=30)
    others = [c for c in CAUSES if c != cause]
    while t < end:
        t += dt.timedelta(seconds=R.randint(2, 9))
        r = R.random()
        if r < 0.80:
            events.append((t, line(svc, fmt, off, t, "INFO", "request ok", req=rid(), path=R.choice(PATHS),
                                   status=200, ms=R.randint(3, 240))))
        elif r < 0.94:
            # a transient failure that recovers: any cause, the root one included
            q, c = rid(), R.choice(CAUSES)
            n = R.randint(1, 2)
            for a in range(1, n + 1):
                events.append((t, line(svc, fmt, off, t, "WARN", "attempt failed, retrying", req=q, attempt=a, cause=c)))
                t += dt.timedelta(seconds=R.randint(1, 3))
            events.append((t, line(svc, fmt, off, t, "INFO", "request ok after retry", req=q, attempt=n + 1)))
        else:
            events.append((t, line(svc, fmt, off, t, "DEBUG", "cache stats", hits=R.randint(100, 9000), misses=R.randint(0, 400))))
    # the root cause: the first request that fails for good
    q = rid()
    for a in range(1, 4):
        ta = t_fail - dt.timedelta(seconds=(4 - a) * 2)
        events.append((ta, line(svc, fmt, off, ta, "WARN", "attempt failed, retrying" if a < 3 else "attempt failed", req=q, attempt=a, cause=cause)))
    events.append((t_fail, line(svc, fmt, off, t_fail, "ERROR", GIVE_UP[fmt].format(n=3), req=q)))
    # later permanent failures, some with another cause (only the first one counts)
    for k in range(R.randint(3, 6)):
        tl = t_fail + dt.timedelta(minutes=R.randint(2, 40), seconds=R.randint(0, 59))
        c = cause if R.random() < 0.5 else R.choice(others)
        q2 = rid()
        for a in range(1, 4):
            ta = tl - dt.timedelta(seconds=(4 - a) * 2)
            events.append((ta, line(svc, fmt, off, ta, "WARN", "attempt failed", req=q2, attempt=a, cause=c)))
        events.append((tl, line(svc, fmt, off, tl, "ERROR", GIVE_UP[fmt].format(n=3), req=q2)))
    # an early permanent-looking failure that actually recovered (a decoy): attempts 1-3 fail, attempt 4 succeeds
    td = t_fail - dt.timedelta(minutes=R.randint(15, 50))
    q3, c3 = rid(), R.choice(others)
    for a in range(1, 4):
        ta = td + dt.timedelta(seconds=a * 2)
        events.append((ta, line(svc, fmt, off, ta, "WARN", "attempt failed, retrying", req=q3, attempt=a, cause=c3)))
    events.append((td + dt.timedelta(seconds=9), line(svc, fmt, off, td + dt.timedelta(seconds=9), "INFO", "request ok after retry", req=q3, attempt=4)))
    events.sort(key=lambda e: e[0])
    return "\n".join(e[1] for e in events) + "\n"


for svc, (fmt, off, cause, ff) in TRUTH.items():
    w(f"logs/{svc}.log", gen_log(svc, fmt, off, cause, ff))

config = {}
for svc in TRUTH:
    config[svc] = {"db_timeout_ms": R.choice([1000, 1500, 2000]), "tls_auto_renew": False,
                   "log_retention_days": R.choice([14, 30]), "memory_mb": R.choice([512, 1024]),
                   "replicas": R.randint(2, 6)}
w("config/services.json", json.dumps(config, indent=2) + "\n")

w("RUNBOOK.md", textwrap.dedent("""
    # Outage runbook

    ## Finding a service's root cause

    A request may be tried several times. It **failed for good** when its last attempt failed and nothing later succeeded for it: each service's log says so in its own words (look at a few lines of each log first: the services use different log formats).

    The **root cause** of a service's outage is the cause of its **first** request that failed for good: the `cause` on that request's failed attempts. Ignore transient failures that later succeeded, and failures after the first.

    Log times: services log in their own time zone. A time with `Z` is UTC; `+02:00` is two hours ahead of UTC. The syslog-style logs (no year, no zone) come from hosts on UTC+02:00, except `search`, which runs on UTC.

    ## What to do about each cause

    | Cause | Action | Config change in `config/services.json` |
    |---|---|---|
    | TIMEOUT_DB | Raise db_timeout_ms to 5000 | `db_timeout_ms`: 5000 |
    | TLS_EXPIRED | Turn on tls_auto_renew | `tls_auto_renew`: true |
    | RATE_LIMITED | Page the vendor | none |
    | DISK_FULL | Set log_retention_days to 3 | `log_retention_days`: 3 |
    | OOM_KILLED | Raise memory_mb to 2048 | `memory_mb`: 2048 |
    | DNS_FAIL | Page network on-call | none |

    Change nothing else in the config.
"""))

with open(os.path.join(here, "truth.json"), "w") as f:
    json.dump({s: {"cause": c, "first_failure_utc": ff} for s, (_, _, c, ff) in TRUTH.items()}, f, indent=2)
print("ok")
