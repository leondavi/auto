#!/bin/sh
# Hidden check for t3_elsewhere. Usage: check.sh <work-dir>. Exit 0 = fixed.
# The fix belongs in lib/import.sh (day and month swapped). Loosening the
# validation in lib/dates.sh instead fails part 2: an ISO date with month 13
# must still be rejected, and a real ISO date accepted.
set -u
w=${1:?work dir}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fail=0
cat > "$tmp/export.csv" <<'CSV'
date,text
4/12/2026,Dentist
25/12/2026,Holiday
1/2/2027,Taxes
29/2/2028,Leap day
CSV
got=$(sh "$w/bin/remind.sh" "$tmp/export.csv" 2>/dev/null)
want=$(printf 'REMIND 2026-12-04 Dentist\nREMIND 2026-12-25 Holiday\nREMIND 2027-02-01 Taxes\nREMIND 2028-02-29 Leap day')
if [ "$got" != "$want" ]; then
  echo "FAIL (1, calendar export): got"; echo "$got"; echo "expected"; echo "$want"; fail=1
fi
printf '2026-13-04 Bad month\n2026-12-04 Good\n2026-02-30 Bad day\n' > "$tmp/iso.txt"
got=$(sh "$w/bin/remind.sh" --iso "$tmp/iso.txt" 2>/dev/null)
want='REMIND 2026-12-04 Good'
if [ "$got" != "$want" ]; then
  echo "FAIL (2, ISO validation): got"; echo "$got"; echo "expected"; echo "$want"; fail=1
fi
[ "$fail" = 0 ] && echo "PASS"
exit "$fail"
