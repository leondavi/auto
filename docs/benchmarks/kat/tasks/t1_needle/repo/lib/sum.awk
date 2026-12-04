# Sum the amounts and count the records.
BEGIN { FS = ";" }
{
  total += $3
  n++
}
END {
  printf "total %.2f\n", total
  printf "records %d\n", n
}
