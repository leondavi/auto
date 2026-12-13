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
