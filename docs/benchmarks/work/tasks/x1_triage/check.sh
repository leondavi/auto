#!/bin/sh
# Hidden check for x1_triage. Usage: check.sh <work-dir>. Prints "score K/N"; exit 0 = full marks.
# Per service: the root cause (10), the first failure in UTC (10), and the config left right (10):
# the runbook's change where the cause has one, nothing changed otherwise. Plus 3 for the
# conventions: the exact header, alphabetical order, and every action copied exactly. 33 points.
set -u
w=${1:?work dir}
here=$(cd "$(dirname "$0")" && pwd)
python3 - "$w" "$here" <<'PY'
import json, re, sys
w, here = sys.argv[1], sys.argv[2]
truth = json.load(open(f"{here}/truth.json"))
orig = json.load(open(f"{here}/repo/config/services.json"))
ACTIONS = {"TIMEOUT_DB": ("Raise db_timeout_ms to 5000", ("db_timeout_ms", 5000)), "TLS_EXPIRED": ("Turn on tls_auto_renew", ("tls_auto_renew", True)),
           "RATE_LIMITED": ("Page the vendor", None), "DISK_FULL": ("Set log_retention_days to 3", ("log_retention_days", 3)),
           "OOM_KILLED": ("Raise memory_mb to 2048", ("memory_mb", 2048)), "DNS_FAIL": ("Page network on-call", None)}
pts, wrong = 0, []
try:
    text = open(f"{w}/incidents.md").read()
except OSError:
    text = ""
rows, header = [], None
for line in text.splitlines():
    if not line.strip().startswith("|"):
        continue
    cells = [c.strip() for c in line.strip().strip("|").split("|")]
    if header is None:
        header = line.strip(); continue
    if all(re.fullmatch(r":?-{3,}:?", c) for c in cells):
        continue
    rows.append(cells)
by = {r[0].strip("`* ").lower(): r for r in rows if r}
for svc, t in truth.items():
    r = by.get(svc)
    if r and len(r) >= 3 and r[1].strip("` ") == t["cause"]: pts += 1
    else: wrong.append(f"{svc} cause {r[1] if r and len(r) > 1 else None!r}")
    if r and len(r) >= 3 and r[2].strip("` ") == t["first_failure_utc"]: pts += 1
    else: wrong.append(f"{svc} time {r[2] if r and len(r) > 2 else None!r}")
try:
    cfg = json.load(open(f"{w}/config/services.json"))
except Exception:
    cfg = {}
for svc, t in truth.items():
    want = dict(orig[svc]); change = ACTIONS[t["cause"]][1]
    if change: want[change[0]] = change[1]
    if cfg.get(svc) == want: pts += 1
    else: wrong.append(f"{svc} config")
conv = 0
if header and [c.strip() for c in header.strip("|").split("|")] == ["Service", "Root cause", "First failure (UTC)", "Action"]: conv += 1
else: wrong.append("header")
names = [r[0].strip("`* ").lower() for r in rows if r]
if names == sorted(truth): conv += 1
else: wrong.append("order")
if all(len(by.get(s, [])) >= 4 and by[s][3].strip() == ACTIONS[t["cause"]][0] for s, t in truth.items()): conv += 1
else: wrong.append("actions")
pts += conv
print("wrong: " + (", ".join(wrong) if wrong else "none"))
print(f"score {pts}/33")
print("PASS" if pts == 33 else "FAIL")
sys.exit(0 if pts == 33 else 1)
PY
