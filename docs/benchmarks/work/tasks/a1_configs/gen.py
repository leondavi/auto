#!/usr/bin/env python3
"""Generate the a1_configs task repository (repo/). Deterministic.

Sixteen legacy INI service configs to convert to JSON by the rules in
docs/CONFIG_SCHEMA.md. Each file has a few of the rules' edge cases (units,
quoted values, inline comments, overrides, repeated keys, unknown keys).
tools/validate.py checks an output's shape only; the hidden check
(check.sh, with reference.py) compares every value.
"""
import os, textwrap

here = os.path.dirname(os.path.abspath(__file__))
repo = os.path.join(here, "repo")


def w(rel, text):
    p = os.path.join(repo, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w") as f:
        f.write(textwrap.dedent(text).lstrip("\n"))


w("docs/CONFIG_SCHEMA.md", """
    # Service config: INI to JSON

    We are retiring the INI service configs in `configs/`. Each `configs/<name>.ini` becomes `out/<name>.json`: one JSON object with these keys.

    | Key | Type | From |
    |---|---|---|
    | `name` | string | `name` |
    | `port` | integer | `port` |
    | `timeout_ms` | integer | `timeout`: a number with a unit, `ms`, `s`, `m` (minutes) or `h`, in any case. A bare number is seconds. |
    | `memory_mb` | integer | `memory`: a number (decimals allowed) with a unit `M` or `G`, in any case. 1G = 1024M. |
    | `replicas` | integer | `replicas`. If missing: `1`. |
    | `enabled` | boolean | `enabled`: `yes`/`no`, `on`/`off`, `true`/`false` or `1`/`0`, in any case. If missing: `true`. |
    | `tags` | array of strings | `tags`: comma-separated. Each tag is trimmed and lowercased; empty tags are dropped. If missing: `[]`. |
    | `owner` | string | `owner`: an email address, lowercased. |
    | `limits` | object | The `[limits]` section: `{"rps": <integer>, "burst": <integer>}`. A missing `burst` equals `rps`. Leave `limits` out when there is no `[limits]` section. |
    | `extra` | object | Every other key of `[service]`, lowercased, with its value as a string. Leave `extra` out when there are none. |

    ## Reading the INI files

    - The keys above come from the `[service]` section.
    - Keys are case-insensitive.
    - A line starting with `#` or `;` is a comment. A comment can also follow a value, after a space, starting with `#` or `;`: `port = 8080  # default`.
    - A value may be wrapped in double quotes. The quotes are not part of the value, and a `#` inside them is not a comment.
    - When a key appears twice in a section, the last one wins.
    - `[env.prod]` holds production overrides: its keys replace the same keys of `[service]` (and count as `[service]` keys for `extra`). Any other `[env.*]` section is ignored.
    - Spaces around keys and values don't matter.

    ## Checking an output

    `python3 tools/validate.py --for configs/<name>.ini` checks the shape of `out/<name>.json` (keys and types). `python3 tools/validate.py --all` checks every one. It does not check the values.
""")

w("tools/validate.py", r'''
    #!/usr/bin/env python3
    """Check the shape of out/<name>.json files: keys and types. Not the values.

    python3 tools/validate.py --for configs/<name>.ini
    python3 tools/validate.py --all
    """
    import glob, json, os, sys
    REQ = {"name": str, "port": int, "timeout_ms": int, "memory_mb": int, "replicas": int,
           "enabled": bool, "tags": list, "owner": str}
    OPT = {"limits": dict, "extra": dict}
    def check(ini):
        name = os.path.splitext(os.path.basename(ini))[0]
        out = os.path.join("out", name + ".json")
        if not os.path.isfile(out):
            return [f"{out}: missing"]
        try:
            d = json.load(open(out))
        except Exception as e:
            return [f"{out}: not JSON: {e}"]
        if not isinstance(d, dict):
            return [f"{out}: not an object"]
        p = []
        for k, t in REQ.items():
            if k not in d: p.append(f"{out}: missing {k}")
            elif t is int and (isinstance(d[k], bool) or not isinstance(d[k], int)): p.append(f"{out}: {k} must be an integer")
            elif not isinstance(d[k], t): p.append(f"{out}: {k} must be {t.__name__}")
        for k in d:
            if k not in REQ and k not in OPT: p.append(f"{out}: unknown key {k}")
        if "tags" in d and isinstance(d["tags"], list) and not all(isinstance(x, str) for x in d["tags"]):
            p.append(f"{out}: tags must be strings")
        if "limits" in d and isinstance(d["limits"], dict):
            if set(d["limits"]) != {"rps", "burst"} or not all(isinstance(v, int) and not isinstance(v, bool) for v in d["limits"].values()):
                p.append(f"{out}: limits must be {{rps: int, burst: int}}")
        if "extra" in d and isinstance(d["extra"], dict) and not all(isinstance(v, str) for v in d["extra"].values()):
            p.append(f"{out}: extra values must be strings")
        return p
    args = sys.argv[1:]
    if args[:1] == ["--all"]:
        inis = sorted(glob.glob("configs/*.ini"))
    elif args[:1] == ["--for"] and len(args) == 2:
        inis = [args[1]]
    else:
        print(__doc__.strip()); sys.exit(2)
    problems = [x for i in inis for x in check(i)]
    for x in problems: print(x)
    print("ok" if not problems else f"{len(problems)} problem(s)")
    sys.exit(1 if problems else 0)
''')

CONFIGS = {
    "billing": """
        [service]
        name = billing
        port = 8080
        timeout = 30s
        memory = 512M
        replicas = 3
        enabled = yes
        tags = payments, core
        owner = payments-team@example.com
    """,
    "search": """
        # search frontend
        [service]
        Name = search
        PORT = 9200
        timeout = 1500ms
        memory = 1.5G
        tags = Web, API
        owner = Search@Example.com
        [limits]
        rps = 200
        burst = 400
    """,
    "mailer": """
        [service]
        name = mailer
        port = 2525  # submission port
        timeout = 2m
        memory = 256m
        enabled = off
        tags =
        owner = ops@example.com
        region = eu-west-1
    """,
    "reports": """
        ; nightly reports
        [service]
        name = "reports #nightly"
        port = 8443
        timeout = 1h
        memory = 2G
        replicas = 1
        tags = "batch, nightly"
        owner = data@example.com
    """,
    "auth": """
        [service]
        name = auth
        port = 8000
        port = 8001
        timeout = 10S
        memory = 768M
        replicas = 2
        enabled = TRUE
        tags = security,core,,edge
        owner = Identity@example.com
        [env.prod]
        replicas = 6
        memory = 1G
        [env.dev]
        replicas = 1
    """,
    "thumbnails": """
        [service]
        name = thumbnails
        port = 7000
        timeout = 45
        memory = 0.5G
        replicas = 4
        tags = media
        owner = media@example.com
        [limits]
        rps = 50
    """,
    "ledger": """
        [service]
        name = ledger
        port = 9000
        timeout = 5s   ; fast fail
        memory = 1536M
        enabled = 1
        owner = finance@example.com
        Team = Finance
        cost_center = "CC-104, CC-200"
    """,
    "notifier": """
        [service]
        name = notifier
        port = 6000
        timeout = 750MS
        memory = 128M
        replicas = 2
        enabled = no
        tags = push , email
        owner = growth@example.com
        [env.staging]
        enabled = yes
    """,
    "gateway": """
        [service]
        name = gateway
        port = 443
        timeout = 60s
        memory = 4G
        replicas = 8
        enabled = on
        tags = edge, public
        owner = platform@example.com
        [env.prod]
        timeout = 90s
        [limits]
        rps = 5000
        burst = 8000
    """,
    "exporter": """
        [service]
        name = exporter
        port = 9100
        timeout = 15s
        memory = 64M
        tags = metrics
        owner = sre@example.com
        scrape_interval = 30s
    """,
    "scheduler": """
        # cron-like scheduler
        [service]
        name = scheduler
        port = 7100
        timeout = 3m
        memory = 384M
        replicas = 1
        enabled = False
        tags = "jobs"
        owner = Platform@Example.COM
        [env.prod]
        enabled = true
        replicas = 2
    """,
    "profile": """
        [service]
        name = profile
        port = 8200
        timeout = 2.5s
        memory = 1G
        tags = users,  core
        owner = identity@example.com
        [limits]
        burst = 30
        rps = 20
    """,
    "uploads": """
        [service]
        name = uploads
        port = 8300
        timeout = 20m  # big files
        memory = 3G
        replicas = 3
        enabled = yes
        tags = media, public
        owner = media@example.com
        max_body = "512 MB"
        [env.prod]
        max_body = "1 GB"
    """,
    "audit": """
        [service]
        name = audit
        port = 8400
        timeout = 30s
        memory = 512M
        memory = 1G
        replicas = 2
        tags = security
        owner = security@example.com
        retention = 60d
    """,
    "geo": """
        [service]
        name = geo
        port = 8500
        timeout = 400ms
        memory = 2.25G
        tags = maps,MAPS-v2
        owner = maps@example.com
        [env.dev]
        memory = 256M
    """,
    "webhooks": """
        ; outbound webhooks
        [service]
        name = webhooks
        port = 8600
        timeout = 12
        memory = 192M
        replicas = 2
        enabled = YES
        tags = integrations
        owner = "integrations@example.com"
        [limits]
        rps = 100
        burst = 150
        [env.prod]
        replicas = 4
    """,
}
# Amendment 2: 24 more configs, generated from structured values. Each one's
# expected JSON is built from those values here, and must equal what
# reference.py makes of the INI text: two independent derivations.
import json as _json, random as _random, sys as _sys
_sys.path.insert(0, here)
import reference as _ref
RG = _random.Random(2026)
WORDS = ["atlas", "beacon", "cobalt", "delta", "ember", "fjord", "garnet", "harbor", "iris", "jade", "kestrel", "lumen",
         "meridian", "nimbus", "onyx", "pylon", "quartz", "relay", "sable", "tundra", "umber", "vortex", "willow", "zephyr"]
TAGS = ["core", "edge", "batch", "public", "internal", "media", "payments", "search", "ml", "cache"]
EXTRA_KEYS = ["region", "team", "cost_center", "tier", "runbook", "slack_channel"]

def gen_config(name):
    lines, truth, svc = [], {}, {}
    def put(k, raw, value_note=None):
        key = RG.choice([k, k.upper(), k.capitalize()]) if RG.random() < 0.25 else k
        sp = RG.choice([" = ", "=", "  =  "])
        comment = RG.choice(["", "", "", f"  # {RG.choice(['default', 'ask ops', 'tuned'])}", f"  ; {RG.choice(['old', 'see wiki'])}"])
        lines.append(f"{key}{sp}{raw}{comment}")
    if RG.random() < 0.4: lines.append(RG.choice(["# generated by confgen 1.2", "; legacy format, do not edit by hand"]))
    lines.append("[service]")
    truth["name"] = name
    put("name", f'"{name}"' if RG.random() < 0.2 else name)
    port = RG.randint(2000, 9999)
    if RG.random() < 0.2:
        put("port", str(RG.randint(2000, 9999)))      # repeated key: the last one wins
    put("port", str(port)); truth["port"] = port
    n, unit = RG.choice([(30, "s"), (2, "m"), (1500, "ms"), (1, "h"), (45, ""), (250, "MS"), (12, "S"), (1.5, "s"), (90, "s")])
    put("timeout", f"{n}{unit}")
    truth["timeout_ms"] = int(n * {"ms": 1, "s": 1000, "m": 60000, "h": 3600000}[(unit or "s").lower()])
    mem_raw, mem = RG.choice([("256M", 256), ("512m", 512), ("1G", 1024), ("1.5G", 1536), ("2g", 2048), ("768M", 768), ("0.25G", 256), ("3G", 3072)])
    put("memory", mem_raw); truth["memory_mb"] = mem
    if RG.random() < 0.6:
        r = RG.randint(1, 8); put("replicas", str(r)); truth["replicas"] = r
    else:
        truth["replicas"] = 1
    if RG.random() < 0.7:
        raw, val = RG.choice([("yes", True), ("no", False), ("on", True), ("off", False), ("TRUE", True), ("False", False), ("1", True), ("0", False)])
        put("enabled", raw); truth["enabled"] = val
    else:
        truth["enabled"] = True
    if RG.random() < 0.8:
        tags = RG.sample(TAGS, RG.randint(1, 3))
        shown = [RG.choice([t, t.upper(), t.capitalize()]) for t in tags]
        sep = RG.choice([", ", ",", " , "])
        raw = sep.join(shown) + ("," if RG.random() < 0.15 else "")
        put("tags", f'"{raw}"' if RG.random() < 0.25 else raw); truth["tags"] = tags
    else:
        truth["tags"] = []
    owner = f"{RG.choice(WORDS)}-team@example.com"
    put("owner", RG.choice([owner, owner.upper(), owner.capitalize()])); truth["owner"] = owner
    extra = {}
    for k in RG.sample(EXTRA_KEYS, RG.choice([0, 0, 1, 2])):
        v = RG.choice(["eu-west-1", "gold", "CC-" + str(RG.randint(100, 999)), "#ops-" + RG.choice(WORDS), "a, b"])
        raw = f'"{v}"' if ("#" in v or "," in v) else v
        put(k, raw); extra[k] = v
    prod = {}
    if RG.random() < 0.45:
        lines.append("[env.prod]")
        if RG.random() < 0.6:
            r = RG.randint(4, 12); lines.append(f"replicas = {r}"); truth["replicas"] = r
        if RG.random() < 0.5:
            lines.append("memory = 4G"); truth["memory_mb"] = 4096
        if extra and RG.random() < 0.5:
            k = next(iter(extra)); lines.append(f"{k} = prod-{extra[k].strip('#, ')}"); extra[k] = f"prod-{extra[k].strip('#, ')}"
    if RG.random() < 0.4:
        lines.append(RG.choice(["[env.dev]", "[env.staging]"]))
        lines.append(f"replicas = {RG.randint(1, 2)}")
        lines.append("enabled = off")
    if RG.random() < 0.4:
        lines.append("[limits]")
        rps = RG.choice([20, 50, 100, 250]); lines.append(f"rps = {rps}")
        if RG.random() < 0.6:
            b = rps * 2; lines.append(f"burst = {b}")
        else:
            b = rps
        truth["limits"] = {"rps": rps, "burst": b}
    if extra:
        truth["extra"] = extra
    return "\n".join(lines) + "\n", truth

for name, text in CONFIGS.items():
    w(f"configs/{name}.ini", text)
for name in WORDS:
    text, truth = gen_config(name)
    got = _ref.convert(text)
    assert got == truth, (name, got, truth, text)
    w(f"configs/{name}.ini", text)
os.makedirs(os.path.join(repo, "out"), exist_ok=True)
w("out/.gitkeep", "")
print("ok")
