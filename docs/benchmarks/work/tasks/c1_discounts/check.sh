#!/bin/sh
# Hidden check for c1_discounts. Usage: check.sh <work-dir>. Prints "score K/N"; exit 0 = full marks.
# Runs the 24 hidden acceptance tests (hidden/, written from docs/DISCOUNTS.md) on a copy of the
# work, plus the project's own test suite, which must still pass. Score = hidden tests passed.
set -u
w=${1:?work dir}
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp -R "$w/." "$tmp/"
own=$(cd "$tmp" && python3 -m unittest discover -s tests 2>&1 | tail -n 1)
cp "$here/hidden/test_hidden_discounts.py" "$tmp/tests/"
cd "$tmp" && python3 - "$own" <<'PY'
import sys, unittest
own = sys.argv[1].strip()
suite = unittest.defaultTestLoader.discover("tests", pattern="test_hidden_discounts.py")
r = unittest.TestResult()
suite.run(r)
n = r.testsRun
# a failing subtest counts once, against its test method
bad = sorted({getattr(t, "test_case", t).id().split(".")[-1] for t, _ in r.failures + r.errors})
if n == 0:
    bad, n = ["(hidden tests could not load: " + (r.errors[0][1].splitlines()[-1] if r.errors else "?") + ")"], 24
k = n - len(bad)
print("failed: " + (", ".join(bad) if bad else "none"))
print(f"own tests: {own}")
print(f"score {k}/24")
ok = k == 24 and own.startswith("OK")
print("PASS" if ok else "FAIL")
sys.exit(0 if ok else 1)
PY
