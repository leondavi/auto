import os
import unittest
from decimal import Decimal

from invoicer import loader, render_csv, render_text, totals
from invoicer.money import round_cents

HERE = os.path.dirname(__file__)
SAMPLE = os.path.join(HERE, "..", "samples", "inv-1001.json")


class TestMoney(unittest.TestCase):
    def test_round_half_up(self):
        self.assertEqual(round_cents(Decimal("2.345")), Decimal("2.35"))
        self.assertEqual(round_cents(Decimal("2.344")), Decimal("2.34"))


class TestLoader(unittest.TestCase):
    def test_loads_sample(self):
        inv = loader.load(SAMPLE)
        self.assertEqual(inv.number, "INV-1001")
        self.assertEqual(len(inv.items), 3)

    def test_rejects_negative_price(self):
        with self.assertRaises(ValueError):
            loader.load_dict({"number": "1", "customer": "c", "currency": "EUR", "tax_rate": "0.1",
                              "items": [{"description": "x", "quantity": 1, "unit_price": "-1"}]})


class TestTotals(unittest.TestCase):
    def test_sample_totals(self):
        t = totals.compute(loader.load(SAMPLE))
        self.assertEqual(t.subtotal, Decimal("529.73"))   # 360.00 + 86.40 + 83.33 (83.325 rounds up)
        self.assertEqual(t.tax, Decimal("105.95"))
        self.assertEqual(t.total, Decimal("635.68"))


class TestRender(unittest.TestCase):
    def test_text(self):
        out = render_text.render(loader.load(SAMPLE))
        self.assertIn("Subtotal", out)
        self.assertTrue(out.rstrip().endswith("635.68"))

    def test_csv_header(self):
        out = render_csv.render(loader.load(SAMPLE))
        self.assertEqual(out.splitlines()[0], "description,quantity,unit_price,amount,discount,net")


if __name__ == "__main__":
    unittest.main()
