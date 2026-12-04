# sales report

`sh bin/report.sh <store> <utc-midnight-epoch>` prints the store's total for that day.
A store's day runs from its local midnight to the next one; `data/stores.tsv` has each
store's offset from UTC in seconds. Sales are in `data/sales.tsv` (`<unix-seconds> <store> <amount>`).
