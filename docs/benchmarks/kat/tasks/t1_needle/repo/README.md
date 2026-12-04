# ledger

Nightly ingest of bank batch files.

    sh bin/ingest.sh <batch-dir> [out-dir]

Every `*.csv` in the batch folder is semicolon-separated (`id;date;payee;amount`,
one header line). Rows are cleaned, parsed and validated, duplicates (the bank's
mirror re-sends rows) are dropped by transaction id, and the total is written to
`out/totals.txt`. Transaction ids are unique across all batches.

The batch files are deleted after each run; the run log in `logs/` is kept.
