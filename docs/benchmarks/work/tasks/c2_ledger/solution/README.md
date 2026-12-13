# ledgerkit

Merge bank statement exports (CSV) into one ledger and print a monthly summary.

```
python3 -m ledgerkit northbank:samples/northbank-2026-01.csv eastbank:samples/eastbank-2026-01.csv
python3 -m unittest discover -s tests
```

Each bank's export format is described in `ledgerkit/banks.json`: its column names, and whether its dates are month-first (`MDY`) or day-first (`DMY`).
