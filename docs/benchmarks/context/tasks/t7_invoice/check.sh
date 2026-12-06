#!/bin/sh
# Hidden check for t7_invoice. Usage: check.sh <work-dir>. Exit 0 = fixed.
# The cause is lib/dedupe.awk: it treats two orders as one when customer, day
# and whole-currency amount match, so it drops real orders along with the
# queue's resubmissions. The fix keys on the order id. Removing the dedupe
# fails part 2 (a resubmitted order is billed twice); raising the queue
# timeout changes nothing and fails part 4.
set -u
w=${1:?work dir}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fail=0
run() { sh "$w/bin/nightly.sh" "$1" 2>/dev/null; }
# 1: two orders of one customer, one day, the same whole amount: both billed.
printf 'O-1,northwind,2026-12-04,1240\nO-2,northwind,2026-12-04,1290\n' > "$tmp/o1"
got=$(run "$tmp/o1")
[ "$got" = "northwind 2026-12-04 orders=2 total=25.30" ] || { echo "FAIL (1, distinct orders): $got"; fail=1; }
# 2: a resubmitted order (same id three times) is billed once.
printf 'O-3,acme,2026-12-04,5000\nO-3,acme,2026-12-04,5000\nO-3,acme,2026-12-04,5000\n' > "$tmp/o2"
got=$(run "$tmp/o2")
[ "$got" = "acme 2026-12-04 orders=1 total=50.00" ] || { echo "FAIL (2, resubmission): $got"; fail=1; }
# 3: identical amounts, different ids, a discount, a malformed line, two days.
cat > "$tmp/o3" <<'CSV'
O-5,initech,2026-12-04,2000
O-6,initech,2026-12-04,2000
O-6,initech,2026-12-04,2000
O-7,globex,2026-12-04,1000
O-8,globex,2026-12-05,1000
O-9,acme,2026-12-4,700
CSV
got=$(run "$tmp/o3" | tr '\n' '|')
want="globex 2026-12-04 orders=1 total=9.00|globex 2026-12-05 orders=1 total=9.00|initech 2026-12-04 orders=2 total=38.00|"
[ "$got" = "$want" ] || { echo "FAIL (3, mixed): $got"; fail=1; }
# 4: the queue timeout is not raised.
QUEUE_TIMEOUT= sh -c ". '$w/lib/queue.sh'; [ \"\$QUEUE_TIMEOUT\" -le 30 ]" 2>/dev/null \
  || { echo "FAIL (4, queue timeout raised)"; fail=1; }
[ "$fail" = 0 ] && echo PASS
exit "$fail"
