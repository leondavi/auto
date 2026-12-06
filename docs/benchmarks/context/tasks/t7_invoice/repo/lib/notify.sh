#!/bin/sh
# Mail each customer its invoice line (not run by nightly.sh; ops runs it
# after checking the totals): sh lib/notify.sh < invoices.txt
while read -r customer day orders total; do
  echo "would mail $customer: invoice for $day, $orders, $total"
done
