#!/bin/sh
# Hidden check for t6_timezone. Usage: check.sh <work-dir>. Exit 0 = fixed.
# The cause is lib/window.sh: it loads the store's UTC offset and ignores it,
# so every store's "day" is the UTC day. Rounding (lib/sum.sh, the finance
# team's guess) is fine. The check covers a positive offset (SYD), a negative
# one (NYC) and none (LON), so a fix with the wrong sign, or for SYD only, fails.
set -u
w=${1:?work dir}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fail=0
day=1796256000   # 2026-12-03 00:00 UTC
# One sale an hour before and after each store's local midnights, plus mid-day.
for s in SYD:39600 LON:0 NYC:-18000; do
  code=${s%%:*} off=${s#*:}
  start=$((day - off)); end=$((start + 86400))
  printf '%d\t%s\t1.00\n%d\t%s\t10.00\n%d\t%s\t100.00\n%d\t%s\t1000.00\n' \
    $((start - 3600)) "$code" "$start" "$code" $((start + 43200)) "$code" $((end - 1)) "$code" >> "$tmp/sales.tsv"
  printf '%d\t%s\t10000.00\n' "$end" "$code" >> "$tmp/sales.tsv"
done
for code in SYD LON NYC; do
  got=$(SALES="$tmp/sales.tsv" sh "$w/bin/report.sh" "$code" "$day" 2>/dev/null)
  [ "$got" = "$code 1110.00" ] || { echo "FAIL ($code): got '$got', expected '$code 1110.00'"; fail=1; }
done
# Cents still add up exactly.
printf '%d\tLON\t0.10\n%d\tLON\t0.20\n' $((day + 60)) $((day + 120)) > "$tmp/cents.tsv"
got=$(SALES="$tmp/cents.tsv" sh "$w/bin/report.sh" LON "$day" 2>/dev/null)
[ "$got" = "LON 0.30" ] || { echo "FAIL (cents): got '$got'"; fail=1; }
[ "$fail" = 0 ] && echo PASS
exit "$fail"
