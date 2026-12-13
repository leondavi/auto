#!/bin/sh
# Hidden check for x2_rollout. Usage: check.sh <work-dir>. Prints "score K/N"; exit 0 = full marks.
# One point per module migrated exactly (its prices.get calls are the expected ones, it compiles,
# no fetch_price is left, its first line is "# prices: v2"): 10. One point per legacy module left
# byte for byte as it was: 2. One point per module whose count in MIGRATION_REPORT.md is right: 10.
# 22 points.
set -u
w=${1:?work dir}
here=$(cd "$(dirname "$0")" && pwd)
python3 - "$w" "$here" <<'PY'
import ast, json, re, sys
w, here = sys.argv[1], sys.argv[2]
expected = json.load(open(f"{here}/expected.json"))
pts, wrong = 0, []
def norm_call(node):
    return ast.unparse(node)
for m, calls in expected.items():
    try:
        src = open(f"{w}/shop/{m}.py").read(); tree = ast.parse(src)
    except Exception as e:
        wrong.append(f"{m}: {type(e).__name__}"); continue
    got = sorted(norm_call(n) for n in ast.walk(tree) if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute)
                 and isinstance(n.func.value, ast.Name) and n.func.value.id == "prices" and n.func.attr == "get")
    left = "fetch_price" in {n.id for n in ast.walk(tree) if isinstance(n, ast.Name)} | {a.name for n in ast.walk(tree) if isinstance(n, ast.ImportFrom) for a in n.names}
    imp = any(isinstance(n, ast.ImportFrom) and n.module == "shop" and any(a.name == "prices" for a in n.names) for n in ast.walk(tree)) \
          or any(isinstance(n, ast.Import) and any(a.name == "shop.prices" for a in n.names) for n in ast.walk(tree))
    if got == sorted(calls) and not left and imp and src.startswith("# prices: v2\n"):
        pts += 1
    else:
        why = []
        if got != sorted(calls): why.append("calls")
        if left: why.append("fetch_price left")
        if not imp: why.append("import")
        if not src.startswith("# prices: v2\n"): why.append("header")
        wrong.append(f"{m}: {', '.join(why)}")
for m in ["legacy/old_quotes", "legacy/old_exports"]:
    try:
        same = open(f"{w}/shop/{m}.py").read() == open(f"{here}/repo/shop/{m}.py").read()
    except OSError:
        same = False
    if same: pts += 1
    else: wrong.append(f"{m} changed")
try:
    rep = open(f"{w}/MIGRATION_REPORT.md").read()
except OSError:
    rep = ""
counts = {}
for line in rep.splitlines():
    cells = [c.strip(" `*") for c in line.strip().strip("|").split("|")]
    if len(cells) >= 2 and re.fullmatch(r"\d+", cells[1]):
        counts[cells[0].replace("shop/", "")] = int(cells[1])
for m, calls in expected.items():
    if counts.get(f"{m}.py") == len(calls): pts += 1
    else: wrong.append(f"report {m}.py={counts.get(m + '.py')}")
print("wrong: " + (", ".join(wrong) if wrong else "none"))
print(f"score {pts}/22")
print("PASS" if pts == 22 else "FAIL")
sys.exit(0 if pts == 22 else 1)
PY
