import datetime
import os
import unittest
from decimal import Decimal

from ledgerkit.amounts import parse_amount
from ledgerkit.merge import merge
from ledgerkit.parse import read_statement
from ledgerkit.summary import monthly

S = os.path.join(os.path.dirname(__file__), "..", "samples")


class TestAmounts(unittest.TestCase):
    def test_plain(self):
        self.assertEqual(parse_amount("-4.20"), Decimal("-4.20"))

    def test_european(self):
        self.assertEqual(parse_amount("-62,40"), Decimal("-62.40"))


class TestParse(unittest.TestCase):
    def test_westcoop(self):
        t = read_statement(os.path.join(S, "westcoop-2026-01.csv"), "westcoop")
        self.assertEqual([x.date for x in t], [datetime.date(2026, 1, 9), datetime.date(2026, 1, 19)])
        self.assertIsNone(t[0].ref)


class TestMerge(unittest.TestCase):
    def test_same_file_twice(self):
        t = read_statement(os.path.join(S, "westcoop-2026-01.csv"), "westcoop")
        self.assertEqual(len(merge([t, t])), 2)


class TestSummary(unittest.TestCase):
    def test_westcoop_month(self):
        m = monthly(read_statement(os.path.join(S, "westcoop-2026-01.csv"), "westcoop"))
        self.assertEqual(m["2026-01"]["out"], Decimal("57.50"))


if __name__ == "__main__":
    unittest.main()
