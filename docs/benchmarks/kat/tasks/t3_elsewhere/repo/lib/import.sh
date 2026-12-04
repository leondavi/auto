#!/bin/sh
# Calendar export (CSV "date,text", header line first) -> "YYYY-MM-DD text" lines.
# The export writes dates as DD/MM/YYYY; days and months may lack a leading zero.
awk -F',' '
FNR == 1 && $1 == "date" { next }
NF >= 2 {
  n = split($1, d, "/")
  if (n != 3) { printf "import: skipped line %d of %s: no date\n", FNR, FILENAME > "/dev/stderr"; next }
  text = $0
  sub(/^[^,]*,/, "", text)
  printf "%04d-%02d-%02d %s\n", d[3], d[1], d[2], text
}
' "$@"
