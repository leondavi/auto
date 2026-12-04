#!/bin/sh
# Date helpers. Source this file.

# valid_iso YYYY-MM-DD: exit 0 when the date is a real calendar date.
valid_iso() {
  case "$1" in
    [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]) ;;
    *) echo "ERROR dates: not an ISO date: $1" >&2; return 1 ;;
  esac
  y=${1%%-*}; rest=${1#*-}; m=${rest%%-*}; d=${rest#*-}
  m=${m#0}; d=${d#0}
  if [ "$m" -lt 1 ] || [ "$m" -gt 12 ]; then
    echo "ERROR dates: invalid date $1 (month $m)" >&2; return 1
  fi
  max=$(days_in_month "$y" "$m")
  if [ "$d" -lt 1 ] || [ "$d" -gt "$max" ]; then
    echo "ERROR dates: invalid date $1 (day $d)" >&2; return 1
  fi
  return 0
}

# days_in_month YEAR MONTH (month without leading zero)
days_in_month() {
  case "$2" in
    1|3|5|7|8|10|12) echo 31 ;;
    4|6|9|11) echo 30 ;;
    2) if [ $(($1 % 4)) -eq 0 ] && { [ $(($1 % 100)) -ne 0 ] || [ $(($1 % 400)) -eq 0 ]; }; then echo 29; else echo 28; fi ;;
  esac
}
