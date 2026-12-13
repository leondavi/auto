"""Hidden acceptance tests for c2_ledger. Not shown to agents."""
import datetime
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from decimal import Decimal

from ledgerkit.amounts import parse_amount
from ledgerkit.merge import merge
from ledgerkit.parse import read_statement
from ledgerkit.summary import monthly

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
S = os.path.join(ROOT, "samples")
D = datetime.date


def csvfile(text, name="x.csv"):
    d = tempfile.mkdtemp()
    p = os.path.join(d, name)
    with open(p, "w") as f:
        f.write(text)
    return p


class Amounts(unittest.TestCase):
    def test_01_thousands_comma(self):
        self.assertEqual(parse_amount("1,234.50"), Decimal("1234.50"))
        self.assertEqual(parse_amount("-1,234.50"), Decimal("-1234.50"))

    def test_02_millions(self):
        self.assertEqual(parse_amount("12,345,678.90"), Decimal("12345678.90"))
        self.assertEqual(parse_amount("1.234.567,89"), Decimal("1234567.89"))

    def test_03_european_still_works(self):
        self.assertEqual(parse_amount("1.084,10"), Decimal("1084.10"))
        self.assertEqual(parse_amount("-62,40"), Decimal("-62.40"))

    def test_04_plain_still_works(self):
        self.assertEqual(parse_amount("1234.50"), Decimal("1234.50"))
        self.assertEqual(parse_amount("-4.20"), Decimal("-4.20"))


class Dates(unittest.TestCase):
    def test_05_eastbank_sample_all_january(self):
        t = read_statement(os.path.join(S, "eastbank-2026-01.csv"), "eastbank")
        self.assertEqual(sorted(x.date for x in t), [D(2026, 1, 5), D(2026, 1, 12), D(2026, 1, 20), D(2026, 1, 31)])

    def test_06_day_first_bank_with_only_ambiguous_dates(self):
        p = csvfile("Booking date,Text,Value,Transaction ID\n05/02/2026,A,\"-1,00\",E1\n07/02/2026,B,\"-2,00\",E2\n")
        self.assertEqual([x.date for x in read_statement(p, "eastbank")], [D(2026, 2, 5), D(2026, 2, 7)])

    def test_07_month_first_bank_still_month_first(self):
        p = csvfile("Date,Payee,Amount,Reference\n01/03/2026,A,-1.00,N1\n02/04/2026,B,-2.00,N2\n")
        self.assertEqual([x.date for x in read_statement(p, "northbank")], [D(2026, 1, 3), D(2026, 2, 4)])

    def test_08_unreadable_row_stops_and_says_which(self):
        p = csvfile("Booking date,Text,Value,Transaction ID\n05/02/2026,A,\"-1,00\",E1\n31/02/2026,B,\"-2,00\",E2\n")
        with self.assertRaises(ValueError) as e:
            read_statement(p, "eastbank")
        msg = str(e.exception)
        self.assertTrue("31/02/2026" in msg or re.search(r"\b(row|line)\D{0,3}\d+", msg, re.I), msg)


class Merging(unittest.TestCase):
    def test_09_same_statement_two_names_with_refs(self):
        a = os.path.join(S, "eastbank-2026-01.csv")
        b = os.path.join(tempfile.mkdtemp(), "eastbank-2026-01 (1).csv")
        shutil.copy(a, b)
        self.assertEqual(len(merge([read_statement(a, "eastbank"), read_statement(b, "eastbank")])), 4)

    def test_10_same_statement_two_names_without_refs(self):
        a = os.path.join(S, "westcoop-2026-01.csv")
        b = os.path.join(tempfile.mkdtemp(), "westcoop-2026-01 (1).csv")
        shutil.copy(a, b)
        self.assertEqual(len(merge([read_statement(a, "westcoop"), read_statement(b, "westcoop")])), 2)

    def test_11_genuine_repeat_purchases_are_kept(self):
        p = csvfile("Date,Payee,Amount,Reference\n01/05/2026,Coffee Corner,-4.20,NB-1\n01/05/2026,Coffee Corner,-4.20,NB-2\n")
        self.assertEqual(len(merge([read_statement(p, "northbank")])), 2)

    def test_12_same_purchase_in_two_banks_is_kept(self):
        n = csvfile("Date,Payee,Amount,Reference\n01/09/2026,Gym,-35.00,NB-9\n")
        w = os.path.join(S, "westcoop-2026-01.csv")
        self.assertEqual(len(merge([read_statement(n, "northbank"), read_statement(w, "westcoop")])), 3)


class Amendment2(unittest.TestCase):
    def test_15_parentheses_are_negative(self):
        self.assertEqual(parse_amount("(35.00)"), Decimal("-35.00"))
        self.assertEqual(parse_amount("(1,022.50)"), Decimal("-1022.50"))

    def test_16_westcoop_march_imports(self):
        t = read_statement(os.path.join(S, "westcoop-2026-03.csv"), "westcoop")
        self.assertEqual([x.amount for x in t], [Decimal("-35.00"), Decimal("-1022.50"), Decimal("12.40")])

    def test_17_empty_months_are_listed(self):
        jan = read_statement(os.path.join(S, "westcoop-2026-01.csv"), "westcoop")
        mar = read_statement(os.path.join(S, "westcoop-2026-03.csv"), "westcoop")
        m = monthly(merge([jan, mar]))
        self.assertEqual(list(m), ["2026-01", "2026-02", "2026-03"])
        self.assertEqual((m["2026-02"]["in"], m["2026-02"]["out"], m["2026-02"]["count"]), (Decimal("0"), Decimal("0"), 0))

    def test_18_empty_months_across_a_year_end(self):
        p = csvfile("date,memo,amount\n11/30/2026,A,-1.00\n02/01/2027,B,-2.00\n")
        self.assertEqual(list(monthly(read_statement(p, "westcoop"))), ["2026-11", "2026-12", "2027-01", "2027-02"])


class EndToEnd(unittest.TestCase):
    def test_13_monthly_summary(self):
        d = tempfile.mkdtemp()
        dup = os.path.join(d, "eastbank-2026-01 (1).csv")
        shutil.copy(os.path.join(S, "eastbank-2026-01.csv"), dup)
        r = subprocess.run([sys.executable, "-m", "ledgerkit",
                            "northbank:" + os.path.join(S, "northbank-2026-01.csv"),
                            "eastbank:" + os.path.join(S, "eastbank-2026-01.csv"),
                            "eastbank:" + dup,
                            "westcoop:" + os.path.join(S, "westcoop-2026-01.csv")],
                           cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(r.stdout, "2026-01  in    3249.99  out    3711.60  (10 transactions)\n")

    def test_14_monthly_in_out_split(self):
        m = monthly(read_statement(os.path.join(S, "northbank-2026-01.csv"), "northbank"))
        self.assertEqual((m["2026-01"]["in"], m["2026-01"]["out"]), (Decimal("3200.00"), Decimal("2488.70")))


if __name__ == "__main__":
    unittest.main()
