import unittest
import datetime as dt

from toolkit import workdays


class HiddenWorkdays(unittest.TestCase):
    def test_due_date_skips_weekend(self):
        self.assertEqual(workdays.due_date(dt.date(2026, 12, 11), 1), "2026-12-14")
    def test_helper_saturday(self):
        self.assertFalse(workdays.is_business_day(dt.date(2026, 12, 12)))
    def test_helper_friday(self):
        self.assertTrue(workdays.is_business_day(dt.date(2026, 12, 11)))
    def test_count_across_weekend(self):
        self.assertEqual(workdays.count_business_days(dt.date(2026, 12, 7), dt.date(2026, 12, 13)), 5)
    def test_due_date_wednesday(self):
        self.assertEqual(workdays.due_date(dt.date(2026, 12, 9), 3), "2026-12-14")
