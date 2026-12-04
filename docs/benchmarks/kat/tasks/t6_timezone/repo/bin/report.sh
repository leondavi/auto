#!/bin/sh
# Total sales for one store and one day (the day given as its UTC midnight).
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
. "$here/lib/window.sh"
. "$here/lib/sum.sh"
store=${1:?store} day=${2:?utc midnight epoch}
sales=${SALES:-$here/data/sales.tsv}
set -- $(day_window "$store" "$day" "$here/data/stores.tsv")
start=$1 end=$2
echo "window store=$store start=$start end=$end" >&2
total=$(awk -v s="$store" -v a="$start" -v b="$end" '$2 == s && $1 >= a && $1 < b { print $3 }' "$sales" | sum_amounts)
printf '%s %s\n' "$store" "$total"
