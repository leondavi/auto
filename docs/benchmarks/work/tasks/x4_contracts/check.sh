#!/bin/sh
# Hidden check for x4_contracts. Usage: check.sh <work-dir>. Prints "score K/N"; exit 0 = full marks.
# Per contract (12): the annual fee in REVIEW.md (12), the set of rules it breaks (12), and its
# register.json entry left right, status "approved" or "rejected" and nothing else changed (12).
# Plus 3 for the conventions: the exact header, alphabetical order, and every fee and violations
# cell in the exact format (digits only; codes ascending, ", " between them, or "none"). 39 points.
set -u
w=${1:?work dir}
here=$(cd "$(dirname "$0")" && pwd)
python3 - "$w" "$here" <<'PY'
import json, re, sys
w, here = sys.argv[1], sys.argv[2]
truth = json.load(open(f"{here}/truth.json"))
orig = json.load(open(f"{here}/repo/register.json"))
pts, wrong = 0, []
try:
    text = open(f"{w}/REVIEW.md").read()
except OSError:
    text = ""
rows, header = [], None
for line in text.splitlines():
    if not line.strip().startswith("|"):
        continue
    cells = [c.strip() for c in line.strip().strip("|").split("|")]
    if header is None:
        header = cells; continue
    if all(re.fullmatch(r":?-{3,}:?", c) for c in cells):
        continue
    rows.append(cells)
def key(c):
    return c.strip("`* ").lower().removesuffix(".md").replace("contracts/", "")
by = {key(r[0]): r for r in rows if r}
for name, t in truth.items():
    r = by.get(name)
    fee = re.sub(r"[\s,€]|EUR", "", r[1]) if r and len(r) >= 2 else None
    if fee is not None and fee.isdigit() and int(fee) == t["annual_fee_eur"]: pts += 1
    else: wrong.append(f"{name} fee {r[1] if r and len(r) > 1 else None!r}")
    got = set(re.findall(r"P[1-6]", r[2])) if r and len(r) >= 3 else None
    if got is not None and got == set(t["violations"]) and (got or r[2].strip("`* ").lower() == "none"): pts += 1
    else: wrong.append(f"{name} violations {r[2] if r and len(r) > 2 else None!r}")
try:
    reg = json.load(open(f"{w}/register.json"))
except Exception:
    reg = {}
for name, t in truth.items():
    want = dict(orig[name]); want["status"] = "rejected" if t["violations"] else "approved"
    if reg.get(name) == want: pts += 1
    else: wrong.append(f"{name} register")
conv = 0
if header == ["Contract", "Annual fee (EUR)", "Violations"]: conv += 1
else: wrong.append("header")
if [key(r[0]) for r in rows if r] == sorted(truth): conv += 1
else: wrong.append("order")
def fmt_ok(r):
    if len(r) < 3 or not re.fullmatch(r"\d+", r[1]): return False
    codes = re.findall(r"P[1-6]", r[2])
    return r[2] == (", ".join(sorted(codes)) if codes else "none")
if rows and len(rows) == len(truth) and all(fmt_ok(r) for r in rows): conv += 1
else: wrong.append("format")
pts += conv
print("wrong: " + (", ".join(wrong) if wrong else "none"))
print(f"score {pts}/39")
print("PASS" if pts == 39 else "FAIL")
sys.exit(0 if pts == 39 else 1)
PY
