# Apply customer discounts (config/discounts.csv: customer,percent).
# Input and output: order_id,customer,day,amount_cents
BEGIN {
  FS = OFS = ","
  while ((getline line < discounts) > 0) {
    if (line ~ /^#/ || line == "") continue
    split(line, d, ",")
    pct[d[1]] = d[2]
  }
}
{
  if ($2 in pct) $4 = int($4 * (100 - pct[$2]) / 100 + 0.5)
  print
}
