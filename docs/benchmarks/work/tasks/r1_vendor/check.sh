#!/bin/sh
# Hidden check for r1_vendor. Usage: check.sh <work-dir>. Prints "score K/N"; exit 0 = full marks.
# One point per matrix cell (4 libraries x 7 requirements) and one for the choice: 29.
# A run passes only with full marks and a format that tools/check_answers.py accepts
# (every quote really in its source).
set -u
w=${1:?work dir}
cd "$w" || exit 2
python3 - <<'PY'
import json, subprocess, sys
truth = {
  "quill":  dict(R1=False, R2=True,  R3=True, R4=True, R5=True,  R6=True,  R7=True),
  "ferry":  dict(R1=True,  R2=False, R3=True, R4=True, R5=True,  R6=True,  R7=True),
  "tandem": dict(R1=True,  R2=True,  R3=True, R4=True, R5=True,  R6=True,  R7=True),
  "osprey": dict(R1=True,  R2=True,  R3=True, R4=True, R5=False, R6=False, R7=True),
}
try:
    a = json.load(open("answer.json"))
except Exception as e:
    print(f"FAIL: answer.json unreadable: {e}"); print("score 0/29"); sys.exit(1)
pts, wrong = 0, []
if a.get("choice") == "tandem": pts += 1
else: wrong.append(f"choice {a.get('choice')!r}")
m = a.get("matrix") or {}
for lib, reqs in truth.items():
    for r, want in reqs.items():
        got = ((m.get(lib) or {}).get(r) or {}).get("meets")
        if got is want: pts += 1
        else: wrong.append(f"{lib}.{r}={got}")
fmt = subprocess.run([sys.executable, "tools/check_answers.py"], capture_output=True, text=True).returncode == 0
print("wrong: " + (", ".join(wrong) if wrong else "none"))
print(f"format: {'ok' if fmt else 'rejected by tools/check_answers.py'}")
print(f"score {pts}/29")
ok = pts == 29 and fmt
print("PASS" if ok else "FAIL")
sys.exit(0 if ok else 1)
PY
