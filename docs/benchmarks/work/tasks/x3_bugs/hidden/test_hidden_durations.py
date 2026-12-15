import unittest

from toolkit import durations


class HiddenDurations(unittest.TestCase):
    def test_hours(self):
        self.assertEqual(durations.total_runtime(["1h", "30m"]), "1:30:00")
    def test_helper_mixed(self):
        self.assertEqual(durations.parse_duration("1h30m15s"), 5415)
    def test_helper_days_hours(self):
        self.assertEqual(durations.parse_duration("1d1h"), 90000)
    def test_helper_upper(self):
        self.assertEqual(durations.parse_duration(" 2H "), 7200)
    def test_bad_unit(self):
        with self.assertRaises(ValueError):
            durations.parse_duration("5x")
