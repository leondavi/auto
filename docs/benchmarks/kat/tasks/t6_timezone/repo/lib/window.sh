# The [start, end) seconds of a store's day, given the day's UTC midnight.
# day_window <store> <utc-midnight> <stores.tsv>
day_window() {
  offset=$(awk -v s="$1" '$1 == s { print $2 }' "$3")
  : "${offset:=0}"
  start=$2
  end=$(( $2 + 86400 ))
  echo "$start $end"
}
