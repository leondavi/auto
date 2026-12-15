# Invoice files

CSV with a header: `invoice,date,currency,amount_minor,customer`.

- `date` is the invoice date, ISO 8601 (`2026-03-07`).
- `currency` is an ISO 4217 code: EUR, USD, GBP, CHF, JPY or KRW.
- `amount_minor` is the amount in the currency's minor unit, as ISO 4217 defines it: cents for
  EUR, USD, CHF, pence for GBP. JPY and KRW have no minor unit (zero decimals), so their amounts
  are in whole yen and whole won. `fxreport.money.CURRENCY_DECIMALS` lists the decimals.
- Monthly EUR totals are rounded to cents, half to even, once per month (not per invoice).
