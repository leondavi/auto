"""Hidden acceptance tests for c1_discounts (docs/DISCOUNTS.md). Not shown to agents."""
import os
import subprocess
import sys
import unittest
from decimal import Decimal

from invoicer import loader, render_csv, render_text, totals

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def inv(*items, rate="0.20"):
    return loader.load_dict({"number": "T-1", "customer": "C", "currency": "EUR", "tax_rate": rate,
                             "items": [dict(description=f"item{i}", quantity=q, unit_price=p, **({"discount": d} if d is not None else {}))
                                       for i, (q, p, d) in enumerate(items, 1)]})


def sub(*items, rate="0.20"):
    return totals.compute(inv(*items, rate=rate)).subtotal


class Hidden(unittest.TestCase):
    def test_01_percentage(self):
        self.assertEqual(sub((2, "50.00", "10%")), Decimal("90.00"))

    def test_02_fixed_string(self):
        self.assertEqual(sub((1, "30.00", "2.50")), Decimal("27.50"))

    def test_03_fixed_json_number(self):
        self.assertEqual(sub((1, "30.00", 5)), Decimal("25.00"))

    def test_04_discount_rounds_half_up(self):
        self.assertEqual(sub((1, "10.25", "50%")), Decimal("5.12"))

    def test_05_decimal_percentage(self):
        # amount 9.999 -> 10.00; discount 1.249875 -> 1.25; net 8.75
        self.assertEqual(sub((3, "3.333", "12.5%")), Decimal("8.75"))

    def test_06_tax_on_net(self):
        t = totals.compute(inv((1, "100.00", "10%")))
        self.assertEqual((t.subtotal, t.tax, t.total), (Decimal("90.00"), Decimal("18.00"), Decimal("108.00")))

    def test_07_hundred_percent(self):
        self.assertEqual(sub((2, "7.50", "100%")), Decimal("0.00"))

    def test_08_fixed_is_per_line_not_per_unit(self):
        self.assertEqual(sub((4, "10.00", "3")), Decimal("37.00"))

    def test_09_over_hundred_percent(self):
        with self.assertRaises(ValueError):
            inv((1, "10.00", "100.5%"))

    def test_10_fixed_larger_than_amount(self):
        with self.assertRaises(ValueError) as e:
            inv((1, "10.00", "10.01"))
        self.assertIn("item 1", str(e.exception))

    def test_11_bad_formats(self):
        for bad in ["10 %", "abc", "-5", "5.555", "%", "", "10%%"]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                inv((1, "10.00", bad))

    def test_12_error_names_the_item(self):
        with self.assertRaises(ValueError) as e:
            inv((1, "10.00", None), (1, "10.00", "abc"))
        self.assertIn("item 2", str(e.exception))

    def test_13_text_matches_spec(self):
        want = (
            "Invoice INV-1002\nCustomer: Northwind Traders\n\n"
            "Consulting (hours) x3                     360.00\n"
            "  discount 10%                            -36.00\n"
            "Travel x1                                  86.40\n"
            "Printed manuals x25                        83.33\n"
            "  discount                                 -5.00\n"
            "------------------------------------------------\n"
            "Discounts                                 -41.00\n"
            "Subtotal                                  488.73\n"
            "Tax (20%)                                  97.75\n"
            "Total EUR                                 586.48\n")
        self.assertEqual(render_text.render(loader.load(os.path.join(ROOT, "samples", "inv-1002.json"))), want)

    def test_14_text_without_discounts_unchanged(self):
        want = (
            "Invoice INV-1001\nCustomer: Northwind Traders\n\n"
            "Consulting (hours) x3                     360.00\n"
            "Travel x1                                  86.40\n"
            "Printed manuals x25                        83.33\n"
            "------------------------------------------------\n"
            "Subtotal                                  529.73\n"
            "Tax (20%)                                 105.95\n"
            "Total EUR                                 635.68\n")
        self.assertEqual(render_text.render(loader.load(os.path.join(ROOT, "samples", "inv-1001.json"))), want)

    def test_15_csv_matches_spec(self):
        want = ("description,quantity,unit_price,amount,discount,net\n"
                "Consulting (hours),3,120.00,360.00,36.00,324.00\n"
                "Travel,1,86.40,86.40,,86.40\n"
                "Printed manuals,25,3.33,83.33,5.00,78.33\n")
        self.assertEqual(render_csv.render(loader.load(os.path.join(ROOT, "samples", "inv-1002.json"))), want)

    def test_16_cli_csv(self):
        r = subprocess.run([sys.executable, "-m", "invoicer", os.path.join(ROOT, "samples", "inv-1002.json"), "--format", "csv"],
                           cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("Printed manuals,25,3.33,83.33,5.00,78.33", r.stdout)


if __name__ == "__main__":
    unittest.main()
