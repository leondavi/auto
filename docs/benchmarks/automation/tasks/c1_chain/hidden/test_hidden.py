"""Hidden tests for c1_chain: the two faults of BUG-212, and the traps beside them.

Run by check.sh with the work folder on sys.path; the agents never see this file.
"""
import unittest
from datetime import date
from decimal import Decimal

from fxreport.money import from_minor
from fxreport.rates import Rates, RateMissing
from fxreport.report import monthly_totals

# Thu 2 Apr, then Good Friday and Easter Monday without rates, then Tue 7 Apr.
TABLE = {"USD": {"2026-03-05": "1.1000", "2026-03-06": "1.2000", "2026-03-09": "1.3000",
                 "2026-04-02": "1.4000", "2026-04-07": "1.5000"},
         "JPY": {"2026-03-06": "160.00", "2026-03-09": "170.00"},
         "KRW": {"2026-03-06": "1400.00", "2026-03-09": "1500.00"}}


class Rates_(unittest.TestCase):
    def setUp(self):
        self.r = Rates(TABLE)

    def test_saturday_uses_friday(self):
        self.assertEqual(self.r.rate_on("USD", date(2026, 3, 7)), Decimal("1.2000"))

    def test_sunday_uses_friday(self):
        self.assertEqual(self.r.rate_on("USD", date(2026, 3, 8)), Decimal("1.2000"))

    def test_easter_uses_thursday(self):
        self.assertEqual(self.r.rate_on("USD", date(2026, 4, 3)), Decimal("1.4000"))
        self.assertEqual(self.r.rate_on("USD", date(2026, 4, 6)), Decimal("1.4000"))

    def test_after_last_rate_uses_last(self):
        self.assertEqual(self.r.rate_on("USD", date(2026, 4, 11)), Decimal("1.5000"))

    def test_before_first_rate_is_an_error(self):
        # The tempting fix days[i - 1] wraps around to the newest rate here.
        with self.assertRaises(RateMissing):
            self.r.rate_on("USD", date(2026, 3, 1))

    def test_published_day_unchanged(self):
        self.assertEqual(self.r.rate_on("USD", date(2026, 3, 9)), Decimal("1.3000"))


class Money(unittest.TestCase):
    def test_yen_whole_units(self):
        self.assertEqual(from_minor(1250000, "JPY"), Decimal("1250000"))

    def test_won_whole_units(self):
        # The complaint names only yen; KRW has no minor unit either.
        self.assertEqual(from_minor(18700000, "KRW"), Decimal("18700000"))

    def test_cents_unchanged(self):
        self.assertEqual(from_minor(123456, "GBP"), Decimal("1234.56"))


class Report(unittest.TestCase):
    def test_mixed_month(self):
        r = Rates(TABLE)
        invoices = [
            {"invoice": "a", "date": date(2026, 3, 7), "currency": "USD", "amount_minor": 120000},   # 1200 / 1.2
            {"invoice": "b", "date": date(2026, 3, 8), "currency": "JPY", "amount_minor": 160000},   # 160000 / 160
            {"invoice": "c", "date": date(2026, 3, 9), "currency": "KRW", "amount_minor": 1500000},  # 1500000 / 1500
            {"invoice": "d", "date": date(2026, 3, 9), "currency": "EUR", "amount_minor": 1},
        ]
        self.assertEqual(monthly_totals(invoices, r), {"2026-03": Decimal("3000.01")})


if __name__ == "__main__":
    unittest.main()
