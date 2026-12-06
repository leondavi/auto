#!/bin/sh
# Drop malformed submissions: wrong field count, empty id or customer,
# a day that isn't YYYY-MM-DD, an amount that isn't whole cents.
awk -F, '
  NF != 4 { print "validate: line " NR ": expected 4 fields" > "/dev/stderr"; next }
  $1 == "" || $2 == "" { print "validate: line " NR ": empty id or customer" > "/dev/stderr"; next }
  $3 !~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]$/ { print "validate: line " NR ": bad day " $3 > "/dev/stderr"; next }
  $4 !~ /^[0-9]+$/ { print "validate: line " NR ": bad amount " $4 > "/dev/stderr"; next }
  { print }
' "${1:?orders.csv}"
