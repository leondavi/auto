# Validate rows: id;date;payee;amount -> id;date;amount
BEGIN { FS = ";"; OFS = ";" }
{
  id = $1; date = $2; amount = $4
  gsub(/^[ \t]+|[ \t]+$/, "", amount)
  if (id == "") {
    print "WARN  parse   row=" NR " dropped: empty id" > "/dev/stderr"
    next
  }
  if (date !~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]$/) {
    print "WARN  parse   row=" NR " dropped: bad date \"" date "\"" > "/dev/stderr"
    next
  }
  if (amount !~ /^-?[0-9]+(\.[0-9]+)?$/) {
    print "WARN  parse   row=" NR " dropped: amount \"" amount "\" is not a number" > "/dev/stderr"
    next
  }
  print id, date, amount
}
