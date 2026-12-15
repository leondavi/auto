import unittest
from decimal import Decimal

from fxreport.money import from_minor, round_eur


class MoneyTest(unittest.TestCase):
    def test_cents(self):
        self.assertEqual(from_minor(123456, "USD"), Decimal("1234.56"))

    def test_unknown_currency(self):
        with self.assertRaises(ValueError):
            from_minor(100, "XYZ")

    def test_round_half_even(self):
        self.assertEqual(round_eur(Decimal("2.345")), Decimal("2.34"))
        self.assertEqual(round_eur(Decimal("2.355")), Decimal("2.36"))
