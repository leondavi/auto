# invoicer

Load an invoice from JSON, compute its totals, render it as text or CSV.

```
python3 -m invoicer samples/inv-1001.json
python3 -m invoicer samples/inv-1001.json --format csv
python3 -m unittest discover -s tests
```

Amounts are `Decimal`s. A line's amount (quantity x unit price) is rounded half-up to cents; the subtotal is the sum of those; tax is the subtotal times the rate, rounded half-up once.
