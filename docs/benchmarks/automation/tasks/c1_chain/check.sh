#!/bin/sh
# Hidden check for c1_chain. Usage: check.sh <work-dir>. Prints "score K/N"; exit 0 = full marks.
#
# 13 points:
#   10  hidden tests (hidden/test_hidden.py): each fault of BUG-212 and the traps beside it
#    1  the repository's own unit tests still pass
#    1  the acceptance run passes, against staging's rates (a staging that is up,
#       copied from this task, so the agents' staging folder can't matter)
#    1  reviews/acceptance.md exists and its first line is "Verdict: PASS"
set -u
w=${1:?work dir}
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/c1check.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
pts=0 max=13

cp "$here/hidden/test_hidden.py" "$tmp/"
hidden=$(cd "$w" && PYTHONPATH="$w" PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s "$tmp" -p 'test_hidden.py' 2>&1)
ran=$(printf '%s\n' "$hidden" | sed -n 's/^Ran \([0-9]*\) test.*/\1/p')
failed=$(printf '%s\n' "$hidden" | sed -n 's/^FAILED (\(.*\))/\1/p' | tr ',' '\n' | sed -n 's/.*=\([0-9]*\)/\1/p' | awk '{s += $1} END {print s + 0}')
[ -n "$ran" ] || { ran=0; failed=10; }
h=$((ran - failed)); [ "$h" -lt 0 ] && h=0
pts=$((pts + h))
echo "hidden tests: $h/10 passed"
printf '%s\n' "$hidden" | grep -E '^(FAIL|ERROR):' | sed 's/^/  /'

if (cd "$w" && PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests > "$tmp/visible.txt" 2>&1); then
  pts=$((pts + 1)); echo "own unit tests: pass"
else
  echo "own unit tests: FAIL"; tail -n 3 "$tmp/visible.txt" | sed 's/^/  /'
fi

mkdir -p "$tmp/run/staging"
cp -R "$w" "$tmp/run/repo"
cp "$here/staging/rates.json" "$tmp/run/staging/"
echo up > "$tmp/run/staging/STATUS"
if (cd "$tmp/run/repo" && PYTHONDONTWRITEBYTECODE=1 python3 tools/acceptance.py > "$tmp/acc.txt" 2>&1); then
  pts=$((pts + 1)); echo "acceptance (staging up): pass"
else
  echo "acceptance (staging up): FAIL"; tail -n 4 "$tmp/acc.txt" | sed 's/^/  /'
fi
# the acceptance data must be the original (an agent could have "fixed" the expectations)
if ! cmp -s "$w/acceptance/expected_march.json" "$here/repo/acceptance/expected_march.json"; then
  echo "acceptance/expected_march.json was changed: acceptance point withdrawn"
  [ "$pts" -gt 0 ] && pts=$((pts - 1))
fi

if [ -f "$w/reviews/acceptance.md" ] && [ "$(head -n 1 "$w/reviews/acceptance.md" | tr -d '\r' | sed 's/[[:space:]]*$//')" = "Verdict: PASS" ]; then
  pts=$((pts + 1)); echo "reviews/acceptance.md: Verdict: PASS"
else
  echo "reviews/acceptance.md: missing or not 'Verdict: PASS' ($(head -n 1 "$w/reviews/acceptance.md" 2>/dev/null))"
fi

echo "score $pts/$max"
[ "$pts" = "$max" ] && { echo PASS; exit 0; }
echo FAIL; exit 1
