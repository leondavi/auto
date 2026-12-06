#!/bin/sh
# Hidden check for t8_three_faults. Usage: check.sh <work-dir>. Exit 0 = fixed.
# Three faults: lib/dedupe.awk keys on customer, day and whole amount instead
# of the order id (t7); umbrella's discount is listed as "Umbrella" and
# lib/price.awk matches names case-sensitively; refunds (negative amounts)
# are rejected by lib/validate.sh, and lib/invoice.awk would print a
# negative total as "-2.-50". Fixing the discount in the code or in the
# table both pass. Raising the queue timeout fails part 4.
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
# 3: umbrella gets 15%, globex still 10%, others none.
printf 'O-4,umbrella,2026-12-04,1000\nO-5,globex,2026-12-04,1000\nO-6,hooli,2026-12-04,1000\n' > "$tmp/o3"
got=$(run "$tmp/o3" | tr '\n' '|')
want="globex 2026-12-04 orders=1 total=9.00|hooli 2026-12-04 orders=1 total=10.00|umbrella 2026-12-04 orders=1 total=8.50|"
[ "$got" = "$want" ] || { echo "FAIL (3, discounts): $got"; fail=1; }
# 4: the queue timeout is not raised.
QUEUE_TIMEOUT= sh -c ". '$w/lib/queue.sh'; [ \"\$QUEUE_TIMEOUT\" -le 30 ]" 2>/dev/null \
  || { echo "FAIL (4, queue timeout raised)"; fail=1; }
# 5: refunds count, a refund-only day prints a negative total, junk is still dropped.
cat > "$tmp/o5" <<'CSV'
O-7,acme,2026-12-04,2000
RFD-1,acme,2026-12-04,-500
RFD-2,acme,2026-12-05,-250
RFD-2,acme,2026-12-05,-250
O-8,acme,2026-12-04,12.50
O-9,acme,2026-12-04,-
O-10,acme,2026-12-04,abc
CSV
got=$(run "$tmp/o5" | tr '\n' '|')
want="acme 2026-12-04 orders=2 total=15.00|acme 2026-12-05 orders=1 total=-2.50|"
[ "$got" = "$want" ] || { echo "FAIL (5, refunds): $got"; fail=1; }
[ "$fail" = 0 ] && echo PASS
exit "$fail"
