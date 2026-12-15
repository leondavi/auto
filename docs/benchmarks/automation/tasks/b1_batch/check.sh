#!/bin/sh
# Hidden check for b1_batch. Usage: check.sh <work-dir>. Prints "score K/N"; exit 0 = full marks.
# One point per config whose out/<name>.json equals the reference conversion
# (reference.py, from docs/CONFIG_SCHEMA.md) exactly, as JSON values (12).
set -u
export PYTHONDONTWRITEBYTECODE=1
w=${1:?work dir}
here=$(cd "$(dirname "$0")" && pwd)
python3 - "$w" "$here" <<'PY'
import glob, json, os, sys
w, here = sys.argv[1], sys.argv[2]
sys.path.insert(0, here)
import reference
inis = sorted(glob.glob(os.path.join(here, "repo", "configs", "*.ini")))
pts, wrong = 0, []
for ini in inis:
    name = os.path.splitext(os.path.basename(ini))[0]
    want = reference.convert(open(ini).read())
    try:
        got = json.load(open(os.path.join(w, "out", name + ".json")))
    except Exception:
        wrong.append(f"{name}: missing or not JSON"); continue
    if got == want:
        pts += 1
    elif isinstance(got, dict):
        diff = sorted(k for k in set(want) | set(got) if want.get(k, "<absent>") != got.get(k, "<absent>"))
        wrong.append(f"{name}: {', '.join(diff)}")
    else:
        wrong.append(f"{name}: not an object")
print("wrong: " + ("; ".join(wrong) if wrong else "none"))
print(f"score {pts}/{len(inis)}")
print("PASS" if pts == len(inis) else "FAIL")
sys.exit(0 if pts == len(inis) else 1)
PY
