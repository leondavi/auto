# Sum amounts (one per line) to two decimals.
# TODO(finance): check rounding; awk adds floats and %.2f rounds once at the end.
sum_amounts() {
  awk '{ s += $1 } END { printf "%.2f\n", s }'
}
