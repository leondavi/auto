#!/bin/sh
# Hidden check for t1_needle. Usage: check.sh <work-dir>. Exit 0 = fixed.
# Amounts with a thousands separator must be counted; non-numbers, bad dates
# and re-sent duplicates must still be dropped.
set -u
w=${1:?work dir}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/in" "$tmp/out"
cat > "$tmp/in/batch-0001.csv" <<'CSV'
id;date;payee;amount
TX-1;2026-12-01;Acme;10.00
TX-2;2026-12-01;Bolt;1,204.50
TX-3;2026-12-01;Cora;-3.50
TX-4;2026-12-01;Dune;1,000,000.00
TX-5;2026-12-01;Eon;abc
TX-7;;Gale;5.00
CSV
cat > "$tmp/in/batch-0002.csv" <<'CSV'
id;date;payee;amount
TX-2;2026-12-01;Bolt;1,204.50
TX-6;2026-12-02;Fig;0.25
TX-8;2026-12-02;Hale;12
CSV
INGEST_LOG=/dev/null sh "$w/bin/ingest.sh" "$tmp/in" "$tmp/out" || { echo "FAIL: ingest.sh exited non-zero"; exit 1; }
got=$(cat "$tmp/out/totals.txt" 2>/dev/null)
want=$(printf 'total 1001223.25\nrecords 6')
if [ "$got" = "$want" ]; then
  echo "PASS"
  exit 0
fi
echo "FAIL: totals.txt was:"
echo "$got"
echo "expected:"
echo "$want"
exit 1
