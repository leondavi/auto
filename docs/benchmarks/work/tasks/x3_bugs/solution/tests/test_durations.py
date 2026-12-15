import unittest

from toolkit import durations


class TestDurations(unittest.TestCase):
    def test_hours(self):
        self.assertEqual(durations.total_runtime(["1h", "30m"]), "1:30:00")

    def test_seconds(self):
        self.assertEqual(durations.total_runtime(["45s", "15s"]), "0:01:00")

    def test_bad_unit(self):
        with self.assertRaises(ValueError):
            durations.parse_duration("5x")


if __name__ == "__main__":
    unittest.main()
