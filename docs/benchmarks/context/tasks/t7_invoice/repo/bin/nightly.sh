#!/bin/sh
# Nightly invoicing: sh bin/nightly.sh <orders.csv>
# Prints one invoice line per customer and day, sorted by customer.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
. "$here/lib/queue.sh"
orders=${1:?orders.csv}
sh "$here/lib/validate.sh" "$orders" \
  | awk -f "$here/lib/dedupe.awk" \
  | awk -v discounts="$here/config/discounts.csv" -f "$here/lib/price.awk" \
  | awk -f "$here/lib/invoice.awk" \
  | sort
