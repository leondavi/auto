import unittest
import datetime as dt

from toolkit import workdays


class TestWorkdays(unittest.TestCase):
    def test_due_date_skips_weekend(self):
        self.assertEqual(workdays.due_date(dt.date(2026, 12, 11), 1), "2026-12-14")

    def test_due_date_midweek(self):
        self.assertEqual(workdays.due_date(dt.date(2026, 12, 7), 2), "2026-12-09")

    def test_count_one_week(self):
        self.assertEqual(workdays.count_business_days(dt.date(2026, 12, 7), dt.date(2026, 12, 11)), 5)


if __name__ == "__main__":
    unittest.main()
