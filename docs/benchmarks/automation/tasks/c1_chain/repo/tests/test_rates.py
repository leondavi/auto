import json
import os
import unittest
from datetime import date

from fxreport.rates import Rates, RateMissing

HERE = os.path.dirname(os.path.abspath(__file__))
SAMPLE = os.path.join(HERE, "..", "data", "rates_sample.json")


class RatesTest(unittest.TestCase):
    def setUp(self):
        self.rates = Rates.load(SAMPLE)
        self.table = json.load(open(SAMPLE))

    def test_published_day(self):
        self.assertEqual(str(self.rates.rate_on("USD", date(2026, 1, 14))), self.table["USD"]["2026-01-14"])

    def test_eur(self):
        self.assertEqual(self.rates.rate_on("EUR", date(2026, 1, 10)), 1)

    def test_unknown_currency(self):
        with self.assertRaises(RateMissing):
            self.rates.rate_on("XYZ", date(2026, 1, 14))
