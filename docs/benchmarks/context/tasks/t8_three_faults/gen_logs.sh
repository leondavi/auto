#!/bin/sh
# t8: the t7 night plus refunds and a discount table from the CRM.
# Regenerate repo/logs/*.log (deterministic; the logs are committed, this
# only documents how they were made). POSIX sh + awk.
#
# The night: 1,500 orders from 40 customers, about a third of them resubmitted
# after a queue timeout (same order id). billing.log's dedupe lines come from
# running the repository's own lib/dedupe.awk over the submissions, so the
# log shows exactly what the bug does: most drops are true resubmissions
# (same id twice), a handful drop a different order of the same customer,
# day and whole-currency amount. northwind's ORD-76312 (12.40) and ORD-76315
# (12.90) are one such pair.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo="$here/repo"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

awk -v subs="$tmp/subs.csv" -v synclog="$repo/logs/sync.log" 'BEGIN {
  seed = 20261204
  n = split("acme globex initech umbrella northwind contoso fabrikam tailspin wingtip litware adventure alpine blueyonder coho fourthcoffee lucerne margie proseware southridge woodgrove hooli piedpiper vandelay kramerica dunder wernham sterling cooper pendant duff krusty soylent tyrell wayne stark oscorp cyberdyne aperture blackmesa", cust, " ")
  t = 23 * 3600
  for (i = 1; i <= 1500; i++) {
    id = sprintf("ORD-%05d", 75000 + i)
    c = cust[1 + r(n)]
    amt = 500 + r(3000) * 150 + r(150)
    if (i == 1312) { c = "northwind"; amt = 1240 }
    if (i == 1315) { c = "northwind"; amt = 1290 }
    w = 1 + r(4)
    t += 3 + r(10); ts(); printf "worker[%d] INFO  pick   order=%s customer=%s queue_depth=%d\n", w, id, c, 20 + r(400)
    if (r(4) == 0) { t += 1; ts(); printf "worker[%d] DEBUG cache  hit customer=%s plan=standard\n", w, c }
    attempts = 1
    if (r(3) == 0) attempts = 2 + (r(4) == 0)
    for (a = 1; a <= attempts; a++) {
      t += 1; ts(); printf "worker[%d] INFO  submit order=%s customer=%s day=2026-12-04 amount=%d attempt=%d\n", w, id, c, amt, a
      print id "," c ",2026-12-04," amt > subs
      if (a < attempts) {
        t += 30; ts(); printf "worker[%d] WARN  queue  timeout after 30s order=%s, resubmitting (attempt %d/3)\n", w, id, a + 1
      }
    }
    t += 1; ts(); printf "worker[%d] INFO  ack    order=%s latency=%dms\n", w, id, 40 + r(900)
    if (r(25) == 0) {
      rf++; rid = sprintf("RFD-%04d", rf); ramt = 200 + r(400) * 25
      t += 2; ts(); printf "worker[%d] INFO  refund order=%s customer=%s day=2026-12-04 amount=-%d for=%s\n", w, rid, c, ramt, id
      print rid "," c ",2026-12-04,-" ramt > subs
    }
    if (r(9) == 0) { t += 1; ts(); printf "worker[%d] DEBUG gc     heap=%dMB freed=%dMB pause=%dms\n", w, 200 + r(120), 30 + r(80), 2 + r(30) }
    if (i % 100 == 0) { t += 1; ts(); printf "worker[0] INFO  stats  picked=%d timeouts_last_100=%d queue_depth=%d\n", i, 25 + r(20), 100 + r(300) }
  }
  # malformed submissions the validator drops
  print "ORD-76901,initech,2026-12-4,1500" > subs
  print "ORD-76902,,2026-12-04,800" > subs
  print "ORD-76903,acme,2026-12-04,12.50" > subs
  # the warehouse sync running at the same time
  s = 23 * 3600
  for (k = 1; k <= 2400; k++) {
    s += 2 + r(14)
    printf "2026-12-%02dT%02d:%02d:%02dZ sync   INFO  sku=SKU-%06d stock=%d reserved=%d warehouse=%s\n", (s >= 86400 ? 5 : 4), int(s % 86400 / 3600), int(s % 3600 / 60), s % 60, 100000 + r(899999), r(5000), r(300), (r(2) ? "east" : "west") > synclog
    if (r(6) == 0) printf "2026-12-%02dT%02d:%02d:%02dZ sync   WARN  order queue latency %dms (threshold 30000ms), sync is holding %d locks\n", (s >= 86400 ? 5 : 4), int(s % 86400 / 3600), int(s % 3600 / 60), s % 60, 28000 + r(9000), 10 + r(90) > synclog
  }
}
function r(m) { seed = (seed * 16807) % 2147483647; return int(seed / 2147483647 * m) }
function ts(  d, h) { d = (t >= 86400 ? 5 : 4); h = int(t % 86400 / 3600); printf "2026-12-%02dT%02d:%02d:%02dZ ", d, h, int(t % 3600 / 60), t % 60 }
' > "$repo/logs/worker.log"

# The billing run over those submissions, with the repository's own pipeline.
sh "$repo/lib/validate.sh" "$tmp/subs.csv" > "$tmp/valid.csv" 2> "$tmp/validate.err"
awk -f "$repo/lib/dedupe.awk" "$tmp/valid.csv" > "$tmp/kept.csv" 2> "$tmp/dedupe.err"
awk -v discounts="$repo/config/discounts.csv" -f "$repo/lib/price.awk" "$tmp/kept.csv" \
  | awk -f "$repo/lib/invoice.awk" | sort > "$tmp/invoices.txt"
awk -F, -v d="$repo/config/discounts.csv" 'BEGIN { while ((getline l < d) > 0) if (l !~ /^#/) { split(l, a, ","); p[a[1]] = a[2] } }
  { c[$2]++ } END { for (k in c) printf "customer=%s orders=%d discount=%s\n", k, c[k], (k in p ? p[k] "%" : "none") }' "$tmp/kept.csv" | sort > "$tmp/price.txt"
awk -v pfile="$tmp/price.txt" -v vfile="$tmp/validate.err" -v dfile="$tmp/dedupe.err" -v ifile="$tmp/invoices.txt" \
    -v nsubs="$(wc -l < "$tmp/subs.csv")" -v nkept="$(wc -l < "$tmp/kept.csv")" 'BEGIN {
  seed = 5; t = 5 * 3600
  ts(); printf "billing INFO  start  submissions=%d source=queue-export-2026-12-04.csv\n", nsubs
  while ((getline l < vfile) > 0) { t += 1; ts(); printf "billing WARN  %s\n", l }
  k = 0
  while ((getline l < dfile) > 0) {
    k++; t += r(2); ts(); printf "billing INFO  %s\n", l
    if (k % 7 == 0) { ts(); printf "billing DEBUG dedupe seen=%d memory=%dKB\n", k * 3, 400 + k }
    if (k % 25 == 0) { t += 1; ts(); printf "billing DEBUG checkpoint written offset=%d\n", k * 2048 }
  }
  t += 2; ts(); printf "billing INFO  dedupe done kept=%d dropped=%d\n", nkept, k
  while ((getline l < pfile) > 0) { t += r(2); ts(); printf "billing DEBUG price  %s\n", l }
  while ((getline l < ifile) > 0) { t += r(3); ts(); printf "billing INFO  invoice %s\n", l }
  t += 1; ts(); printf "billing INFO  done   exit=0\n"
}
function r(m) { seed = (seed * 16807) % 2147483647; return int(seed / 2147483647 * m) }
function ts() { printf "2026-12-05T%02d:%02d:%02dZ ", int(t / 3600), int(t % 3600 / 60), t % 60 }
' > "$repo/logs/billing.log"
wc -c "$repo"/logs/*.log
