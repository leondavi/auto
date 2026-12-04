# Drop rows whose transaction id was already seen (mirror re-sends).
BEGIN { FS = ";"; OFS = ";" }
{
  id = $1
  if (seen[id]++) {
    print "WARN  dedupe  id=" id " dropped: duplicate id" > "/dev/stderr"
    next
  }
  print
}
