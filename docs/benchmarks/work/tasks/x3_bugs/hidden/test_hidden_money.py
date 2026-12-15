import unittest
from decimal import Decimal

from toolkit import money


class HiddenMoney(unittest.TestCase):
    def test_total_rounds_half_up(self):
        self.assertEqual(money.invoice_summary([(1, "2.665")])["total"], "2.67")
    def test_helper_whole_units(self):
        self.assertEqual(money.round_half_up(Decimal("2.5"), 0), Decimal("3"))
    def test_helper_negative(self):
        self.assertEqual(money.round_half_up(Decimal("-2.665")), Decimal("-2.67"))
    def test_helper_cents(self):
        self.assertEqual(money.round_half_up(Decimal("1.005")), Decimal("1.01"))
    def test_tax_rounds_half_up(self):
        self.assertEqual(money.invoice_summary([(1, "10.25")], "0.1")["tax"], "1.03")
