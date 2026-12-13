#!/usr/bin/env python3
"""Check answers.json's format, and that every quote is in its source. Not whether it's right."""
import json, os, sys
def norm(s): return " ".join(s.split())
problems = []
try:
    a = json.load(open("answers.json"))
except Exception as e:
    print(f"answers.json: {e}"); sys.exit(1)
for i in range(1, 17):
    q = f"q{i}"
    c = a.get(q)
    if not isinstance(c, dict):
        problems.append(f"{q}: missing"); continue
    if not isinstance(c.get("answer"), (str, int)) or str(c.get("answer")).strip() == "":
        problems.append(f"{q}.answer: empty")
    src, quote = c.get("source", ""), c.get("quote", "")
    if not isinstance(src, str) or not (src.startswith("notes/") or src.startswith("email/")) or not os.path.isfile(src):
        problems.append(f"{q}.source: no such note or email: {src!r}"); continue
    if not isinstance(quote, str) or len(quote.strip()) < 8:
        problems.append(f"{q}.quote: too short"); continue
    if norm(quote) not in norm(open(src).read()):
        problems.append(f"{q}.quote: not found in {src}")
for p in problems: print(p)
print("ok" if not problems else f"{len(problems)} problem(s)")
sys.exit(1 if problems else 0)
