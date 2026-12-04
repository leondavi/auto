#!/bin/sh
# Hidden check for t2_unnamed. Usage: check.sh <work-dir>. Exit 0 = fixed.
# Names with spaces, 1- to 3-digit totals, and ties (alphabetical by full name).
set -u
w=${1:?work dir}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cat > "$tmp/a.txt" <<'TXT'
# game a
Zoe Park: 90
Al: 7
Maria Jose Ruiz: 50
Bea: 100
Ian: 9
TXT
cat > "$tmp/b.txt" <<'TXT'
Zoe Park: 30
Al: 3
Maria Jose Ruiz: 70
Ian: 1
Cy Twombly: 10
TXT
got=$(sh "$w/bin/leaderboard.sh" "$tmp" 2>/dev/null)
want=$(printf '%2d. %-22s %5d\n' 1 "Maria Jose Ruiz" 120 2 "Zoe Park" 120 3 "Bea" 100 4 "Al" 10 5 "Cy Twombly" 10 6 "Ian" 10)
if [ "$got" = "$want" ]; then
  echo "PASS"
  exit 0
fi
echo "FAIL: leaderboard was:"
echo "$got"
echo "expected:"
echo "$want"
exit 1
