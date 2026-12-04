#!/bin/sh
# The "stale" arm: what happens between the investigation and the fix.
# Ops re-ran two batches (lines appended to the log), and a teammate pushed a
# commit that adds a header to lib/parse.awk and an "empty payee" rule, so the
# lines the investigation cited moved down.
# Usage: stale.sh <work-dir>   (a git repository; the code change is committed)
set -eu
w=${1:?work dir}
log="$w/logs/ingest-2026-11-30.log"
cat >> "$log" <<'EOF'
2026-11-30T09:40:01Z INFO  rerun   requested by ops: batches 0137 0169
2026-11-30T09:40:02Z INFO  fetch   batch=0137 file=batch-0137.csv bytes=8113
2026-11-30T09:40:03Z INFO  parse   batch=0137 rows=196
2026-11-30T09:40:03Z WARN  parse   row=88 dropped: amount "5,000.00" is not a number
2026-11-30T09:40:04Z INFO  parse   batch=0137 accepted=195 dropped=1
2026-11-30T09:40:05Z INFO  fetch   batch=0169 file=batch-0169.csv bytes=7302
2026-11-30T09:40:06Z INFO  parse   batch=0169 rows=177
2026-11-30T09:40:06Z WARN  parse   row=41 dropped: amount "2,017.48" is not a number
2026-11-30T09:40:07Z INFO  parse   batch=0169 accepted=176 dropped=1
2026-11-30T09:40:08Z INFO  rerun   done: totals unchanged
EOF
tmp=$(mktemp)
{
  printf '# parse.awk: validate bank rows.\n'
  printf '# Input:  id;date;payee;amount (semicolon-separated, header removed)\n'
  printf '# Output: id;date;amount\n'
  printf '# Rejected rows are reported on stderr and skipped.\n'
  awk 'NR == 1 { next }
    $0 == "  id = $1; date = $2; amount = $4" { print "  id = $1; date = $2; payee = $3; amount = $4"; next }
    $0 == "  print id, date, amount" {
      print "  if (payee == \"\") {"
      print "    print \"WARN  parse   row=\" NR \" dropped: empty payee\" > \"/dev/stderr\""
      print "    next"
      print "  }"
    }
    { print }' "$w/lib/parse.awk"
} > "$tmp"
mv "$tmp" "$w/lib/parse.awk"
git -C "$w" add lib/parse.awk
git -C "$w" -c user.email=teammate@example.com -c user.name=teammate commit -q -m "parse.awk: header comment; drop rows with an empty payee"
