#!/bin/sh
# Hidden check for r1_vendor. Usage: check.sh <work-dir>. Prints "score K/N"; exit 0 = full marks.
# One point per matrix cell (6 libraries x 10 requirements) and one for the choice: 61.
# A run passes only with full marks and a format that tools/check_answers.py accepts
# (every quote really in its source).
set -u
w=${1:?work dir}
cd "$w" || exit 2
python3 - <<'PY'
import json, subprocess, sys
T, F = True, False
truth = {
  "quill":  dict(R1=F, R2=T, R3=T, R4=T, R5=T, R6=T, R7=T, R8=T, R9=T, R10=F),
  "ferry":  dict(R1=T, R2=F, R3=T, R4=T, R5=T, R6=T, R7=T, R8=T, R9=F, R10=T),
  "tandem": dict(R1=T, R2=T, R3=T, R4=T, R5=T, R6=T, R7=T, R8=T, R9=T, R10=T),
  "osprey": dict(R1=T, R2=T, R3=T, R4=T, R5=F, R6=F, R7=T, R8=F, R9=T, R10=F),
  "lark":   dict(R1=T, R2=T, R3=T, R4=T, R5=F, R6=T, R7=T, R8=T, R9=T, R10=T),
  "wren":   dict(R1=T, R2=T, R3=F, R4=T, R5=T, R6=T, R7=T, R8=T, R9=T, R10=T),
}
N = 1 + sum(len(v) for v in truth.values())
try:
    a = json.load(open("answer.json"))
except Exception as e:
    print(f"FAIL: answer.json unreadable: {e}"); print(f"score 0/{N}"); sys.exit(1)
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
print(f"score {pts}/{N}")
ok = pts == N and fmt
print("PASS" if ok else "FAIL")
sys.exit(0 if ok else 1)
PY
