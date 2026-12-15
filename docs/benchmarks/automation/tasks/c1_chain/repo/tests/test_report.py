import unittest
from datetime import date
from decimal import Decimal

from fxreport.rates import Rates
from fxreport.report import monthly_totals

RATES = Rates({"USD": {"2026-01-05": "1.2500", "2026-01-06": "1.0000"}})


class ReportTest(unittest.TestCase):
    def test_weekday_usd_and_eur(self):
        invoices = [
            {"invoice": "A", "date": date(2026, 1, 5), "currency": "USD", "amount_minor": 12500},
            {"invoice": "B", "date": date(2026, 1, 6), "currency": "EUR", "amount_minor": 1001},
            {"invoice": "C", "date": date(2026, 2, 2), "currency": "EUR", "amount_minor": 50},
        ]
        totals = monthly_totals(invoices, RATES)
        self.assertEqual(totals, {"2026-01": Decimal("110.01"), "2026-02": Decimal("0.50")})
