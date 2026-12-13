#!/usr/bin/env python3
"""Check a migrated module: it compiles, has no fetch_price left, and starts with "# prices: v2".
It does not check that each call was migrated correctly.

python3 tools/check_migration.py shop/<module>.py [...]
python3 tools/check_migration.py --all        # every module outside shop/legacy/
"""
import ast, glob, sys
args = sys.argv[1:]
if args == ["--all"]:
    files = [f for f in sorted(glob.glob("shop/*.py")) if not f.endswith(("__init__.py", "pricing.py", "prices.py"))]
elif args:
    files = args
else:
    print(__doc__.strip()); sys.exit(2)
problems = []
for f in files:
    try:
        src = open(f).read()
    except OSError as e:
        problems.append(f"{f}: {e}"); continue
    if not src.startswith("# prices: v2\n"):
        problems.append(f"{f}: first line is not '# prices: v2'")
    try:
        tree = ast.parse(src)
    except SyntaxError as e:
        problems.append(f"{f}: does not compile: {e}"); continue
    if "fetch_price" in {n.id for n in ast.walk(tree) if isinstance(n, ast.Name)} | {a.name for n in ast.walk(tree) if isinstance(n, ast.ImportFrom) for a in n.names}:
        problems.append(f"{f}: still uses fetch_price")
for p in problems: print(p)
print("ok" if not problems else f"{len(problems)} problem(s)")
sys.exit(1 if problems else 0)
