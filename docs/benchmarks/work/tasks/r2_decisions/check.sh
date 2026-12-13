#!/bin/sh
# Hidden check for r2_decisions. Usage: check.sh <work-dir>. Prints "score K/N"; exit 0 = full marks.
# Per question: one point for the right answer, one for citing a note or email that settles it
# as it stands today (16 questions, 32 points; q9-q16 are in truth_extra.json). Full marks also need a format tools/check_answers.py accepts.
set -u
w=${1:?work dir}
here=$(cd "$(dirname "$0")" && pwd)
cd "$w" || exit 2
python3 - "$here" <<'PY'
import json, re, subprocess, sys
here = sys.argv[1]
def has(*words): return lambda a: all(x in a for x in words)
def num(n): return lambda a: re.fullmatch(rf"\s*{n}(\s*(days?|ms|milliseconds|engineers?|mb|items|characters|hours?|seats))?\s*", a) is not None
def no(word, f): return lambda a: f(a) and word not in a
truth = {
  "q1": (num(60), {"notes/2026-09-08-legal-security.md", "email/2026-09-09-retention-followup.md", "notes/2026-10-20-finance.md"}),
  "q2": (has("priya raman"), {"notes/2026-09-08-legal-security.md"}),
  "q3": (no("pingly", has("kestrel")), {"email/2026-08-30-sms-migration.md"}),
  "q4": (num(250), {"notes/2026-07-02-search.md"}),
  "q5": (has("data platform"), {"notes/2026-06-01-reorg.md", "notes/2026-06-15-payments.md", "notes/2026-11-03-data-platform.md"}),
  "q6": (has("2026-11-23"), {"notes/2026-10-27-release.md"}),
  "q7": (lambda a: num(2)(a) or a.strip() in ("two", "two engineers"), {"notes/2026-04-21-oncall.md", "notes/2026-01-12-platform.md"}),
  "q8": (no("cancel", no("complet", has("postponed"))), {"notes/2026-09-29-eng-leads.md"}),
}
for q, v in json.load(open(f"{here}/truth_extra.json")).items():
    ans = v["answer"].lower()
    if re.fullmatch(r"\d+", ans):
        truth[q] = (num(ans), set(v["sources"]))
    else:
        truth[q] = ((lambda want: lambda a: a.strip(" .") == want)(ans), set(v["sources"]))
try:
    a = json.load(open("answers.json"))
except Exception as e:
    print(f"FAIL: answers.json unreadable: {e}"); print("score 0/32"); sys.exit(1)
pts, wrong = 0, []
for q, (ok, sources) in truth.items():
    c = a.get(q) or {}
    ans = str(c.get("answer", "")).strip().lower()
    if ok(ans): pts += 1
    else: wrong.append(f"{q} answer {c.get('answer')!r}")
    if c.get("source") in sources: pts += 1
    else: wrong.append(f"{q} source {c.get('source')!r}")
fmt = subprocess.run([sys.executable, "tools/check_answers.py"], capture_output=True, text=True).returncode == 0
print("wrong: " + (", ".join(wrong) if wrong else "none"))
print(f"format: {'ok' if fmt else 'rejected by tools/check_answers.py'}")
print(f"score {pts}/32")
ok = pts == 32 and fmt
print("PASS" if ok else "FAIL")
sys.exit(0 if ok else 1)
PY
