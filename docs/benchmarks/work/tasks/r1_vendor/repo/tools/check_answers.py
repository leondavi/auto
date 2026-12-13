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
