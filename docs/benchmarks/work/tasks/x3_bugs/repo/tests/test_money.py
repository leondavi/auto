import unittest
from decimal import Decimal

from toolkit import money


class TestMoney(unittest.TestCase):
    def test_total_rounds_half_up(self):
        self.assertEqual(money.invoice_summary([(1, "2.665")])["total"], "2.67")

    def test_subtotal(self):
        self.assertEqual(money.invoice_summary([(2, "1.50"), (1, "0.25")])["subtotal"], "3.25")

    def test_tax(self):
        self.assertEqual(money.invoice_summary([(1, "10.00")], "0.2")["tax"], "2.00")


if __name__ == "__main__":
    unittest.main()
