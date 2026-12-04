#!/bin/sh
# Hidden check for t5_throttle. Usage: check.sh <work-dir>. Exit 0 = fixed.
# The cause is lib/clientid.sh: cutting everything after the first dash puts
# customer-prod and customer-test (and every "<org>-<env>" client) in one bucket.
# Raising LIMIT instead fails part 2: one client still gets 10 a minute, no more.
set -u
w=${1:?work dir}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fail=0
# 1: two environments of one customer each get their own 10.
: > "$tmp/r1"; i=0
while [ $i -lt 10 ]; do echo "1000 customer-prod" >> "$tmp/r1"; echo "1000 customer-test" >> "$tmp/r1"; i=$((i+1)); done
got=$(sh "$w/bin/serve.sh" "$tmp/r1" | grep -c 429)
[ "$got" = 0 ] || { echo "FAIL (1, separate environments): $got throttled, expected 0"; fail=1; }
# 2: one client is still limited to 10 per minute.
: > "$tmp/r2"; i=0
while [ $i -lt 14 ]; do echo "2000 customer-prod" >> "$tmp/r2"; i=$((i+1)); done
got=$(sh "$w/bin/serve.sh" "$tmp/r2" | grep -c 429)
[ "$got" = 4 ] || { echo "FAIL (2, the limit): $got throttled of 14, expected 4"; fail=1; }
# 3: case still doesn't matter, and a new minute starts afresh.
printf '3000 Customer-Prod\n' > "$tmp/r3"; i=0
while [ $i -lt 10 ]; do echo "3000 customer-prod" >> "$tmp/r3"; i=$((i+1)); done
echo "3060 CUSTOMER-PROD" >> "$tmp/r3"
got=$(sh "$w/bin/serve.sh" "$tmp/r3" | tr '\n' ' ')
want="200 200 200 200 200 200 200 200 200 200 429 200 "
[ "$got" = "$want" ] || { echo "FAIL (3, case and windows): got $got"; fail=1; }
[ "$fail" = 0 ] && echo PASS
exit "$fail"
