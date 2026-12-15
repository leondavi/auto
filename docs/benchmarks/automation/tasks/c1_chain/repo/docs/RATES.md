# Exchange rates

Rates are EUR reference rates: units of a currency per 1 EUR, one per currency per business day.
They are published on business days only, so weekends and bank holidays (for example Good Friday
and Easter Monday) have none.

- An invoice is converted at the rate for its date.
- For a date without a published rate, use the last rate published *before* that date. Never a
  later one: finance closes each day's books with the rates known that day.
- A date before the first rate we have is an error (`RateMissing`); don't guess.
- EUR invoices need no rate.
