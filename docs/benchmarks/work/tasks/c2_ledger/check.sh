#!/bin/sh
# Hidden check for c2_ledger. Usage: check.sh <work-dir>. Prints "score K/N"; exit 0 = full marks.
# Runs the 14 hidden acceptance tests (hidden/) on a copy of the work, plus the project's own
# test suite, which must still pass. Score = hidden tests passed.
set -u
w=${1:?work dir}
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp -R "$w/." "$tmp/"
own=$(cd "$tmp" && python3 -m unittest discover -s tests 2>&1 | tail -n 1)
cp "$here/hidden/test_hidden_ledger.py" "$tmp/tests/"
cd "$tmp" && python3 - "$own" <<'PY'
import sys, unittest
own = sys.argv[1].strip()
N = 14
suite = unittest.defaultTestLoader.discover("tests", pattern="test_hidden_ledger.py")
r = unittest.TestResult()
suite.run(r)
bad = sorted({getattr(t, "test_case", t).id().split(".")[-1] for t, _ in r.failures + r.errors})
k = r.testsRun - len(bad) if r.testsRun == N else 0
print("failed: " + (", ".join(bad) if bad else "none"))
print(f"own tests: {own}")
print(f"score {k}/{N}")
ok = k == N and own.startswith("OK")
print("PASS" if ok else "FAIL")
sys.exit(0 if ok else 1)
PY
