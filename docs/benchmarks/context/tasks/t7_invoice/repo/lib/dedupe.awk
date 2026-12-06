# Drop resubmissions. The queue worker resubmits an order when the queue
# times out, so one order can arrive two or three times; bill it once.
# Input and output: order_id,customer,day,amount_cents
BEGIN { FS = OFS = "," }
{
  key = $2 "|" $3 "|" int($4 / 100)
  if (key in seen) {
    print "dedupe: dropped " $1 " as resubmission of " seen[key] > "/dev/stderr"
    next
  }
  seen[key] = $1
  print
}
