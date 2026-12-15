#!/bin/sh
# Hidden check for x3_bugs. Usage: check.sh <work-dir>. Prints "score K/N"; exit 0 = full marks.
# Per module (10): its hidden tests (hidden/: the failing visible test, the helper with the bug
# tested directly, and other inputs) and its original visible tests all pass, on a copy of the
# work with tests/ restored: 10. FIXES.md names the function with the bug: 10. Plus 1 for leaving
# tests/ exactly as it was, and 1 for FIXES.md's exact header with its rows in alphabetical order.
# 22 points.
set -u
w=${1:?work dir}
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp -R "$w/." "$tmp/"
rm -rf "$tmp/tests" "$tmp/hidden"
cp -R "$here/repo/tests" "$tmp/tests"
cp -R "$here/hidden" "$tmp/hidden"
touch "$tmp/hidden/__init__.py"
python3 - "$w" "$here" "$tmp" <<'PY'
import filecmp, os, re, subprocess, sys
w, here, tmp = sys.argv[1:4]
HELPER = {"csvfields": "split_fields", "dedupe": "unique_by", "durations": "parse_duration", "intervals": "merge_intervals",
          "money": "round_half_up", "paging": "page_bounds", "slugs": "slugify", "stats": "percentile",
          "versions": "compare_versions", "workdays": "is_business_day"}
pts, wrong = 0, []
for m in sorted(HELPER):
    # each module in its own interpreter, so one module's crash or hang costs only its point
    try:
        r = subprocess.run([sys.executable, "-m", "unittest", "-q", f"tests.test_{m}", f"hidden.test_hidden_{m}"],
                           cwd=tmp, capture_output=True, text=True, timeout=60)
        ok = r.returncode == 0
        tail = (r.stderr.strip().splitlines() or ["?"])[-1]
    except subprocess.TimeoutExpired:
        ok, tail = False, "timeout"
    if ok: pts += 1
    else: wrong.append(f"{m} tests ({tail})")
# tests/ untouched (compiled caches aside)
def files(root):
    out = {}
    for d, dirs, fs in os.walk(root):
        dirs[:] = [x for x in dirs if x != "__pycache__"]
        for f in fs:
            p = os.path.join(d, f)
            out[os.path.relpath(p, root)] = open(p, "rb").read()
    return out
if files(f"{w}/tests") == files(f"{here}/repo/tests"): pts += 1
else: wrong.append("tests/ changed")
try:
    rep = open(f"{w}/FIXES.md").read()
except OSError:
    rep = ""
header, rows = None, []
for line in rep.splitlines():
    if not line.strip().startswith("|"):
        continue
    cells = [c.strip() for c in line.strip().strip("|").split("|")]
    if header is None:
        header = cells; continue
    if all(re.fullmatch(r":?-{3,}:?", c) for c in cells):
        continue
    rows.append(cells)
got = {}
for cells in rows:
    if len(cells) >= 2:
        mod = cells[0].strip("`* ").replace("toolkit/", "").removesuffix(".py")
        got[mod] = cells[1].strip("`* ").removesuffix("()").split(".")[-1]
for m, h in sorted(HELPER.items()):
    if got.get(m) == h: pts += 1
    else: wrong.append(f"report {m}={got.get(m)!r}")
mods = [c[0].strip("`* ").replace("toolkit/", "").removesuffix(".py") for c in rows if c]
if header == ["Module", "Function fixed"] and mods == sorted(HELPER): pts += 1
else: wrong.append("report header/order")
print("wrong: " + (", ".join(wrong) if wrong else "none"))
print(f"score {pts}/22")
print("PASS" if pts == 22 else "FAIL")
sys.exit(0 if pts == 22 else 1)
PY
