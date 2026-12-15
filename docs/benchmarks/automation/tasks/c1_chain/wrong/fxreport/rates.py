"""EUR reference rates: units of a currency per 1 EUR, one per business day."""
import bisect
import json
from datetime import date
from decimal import Decimal


class RateMissing(LookupError):
    """No rate can be used for that currency and date."""


class Rates:
    def __init__(self, table):
        """`table`: {"USD": {"2026-03-02": "1.0832", ...}, ...}"""
        self._days = {}
        self._rate = {}
        for currency, by_day in table.items():
            parsed = {date.fromisoformat(d): Decimal(v) for d, v in by_day.items()}
            self._rate[currency] = parsed
            self._days[currency] = sorted(parsed)

    @classmethod
    def load(cls, path):
        with open(path) as f:
            return cls(json.load(f))

    def currencies(self):
        return sorted(self._rate)

    def rate_on(self, currency, day):
        """The rate to convert an invoice in `currency` dated `day` (docs/RATES.md)."""
        if currency == "EUR":
            return Decimal(1)
        if currency not in self._rate:
            raise RateMissing(f"no rates for {currency}")
        if day in self._rate[currency]:
            return self._rate[currency][day]
        days = self._days[currency]
        i = bisect.bisect_left(days, day)
        if i >= len(days):
            raise RateMissing(f"no {currency} rate for {day}")
        return self._rate[currency][days[i - 1]]
