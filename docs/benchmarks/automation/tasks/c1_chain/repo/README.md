# fxreport

Totals invoices in EUR by month, for finance's monthly report.

```
python3 -m fxreport report data/invoices_march.csv --rates data/rates_sample.json
python3 -m unittest discover -s tests       # unit tests (offline)
python3 tools/acceptance.py                 # the March batch against staging's rates
```

Conventions: docs/RATES.md (which rate applies to a day), docs/INVOICES.md (the invoice file).
