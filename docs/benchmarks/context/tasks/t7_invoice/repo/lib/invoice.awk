# One invoice line per customer and day: "<customer> <day> orders=<n> total=<x.yy>"
# Input: order_id,customer,day,amount_cents
BEGIN { FS = "," }
{
  k = $2 " " $3
  n[k]++
  cents[k] += $4
}
END {
  for (k in n) printf "%s orders=%d total=%d.%02d\n", k, n[k], int(cents[k] / 100), cents[k] % 100
}
