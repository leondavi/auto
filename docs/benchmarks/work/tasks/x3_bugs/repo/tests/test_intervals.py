import unittest

from toolkit import intervals


class TestIntervals(unittest.TestCase):
    def test_blocks_sorted(self):
        self.assertEqual(intervals.busy_report([(540, 600), (480, 500)])["blocks"], [(480, 500), (540, 600)])

    def test_overlap_minutes(self):
        self.assertEqual(intervals.busy_report([(480, 540), (530, 600)])["busy_minutes"], 120)

    def test_empty(self):
        self.assertEqual(intervals.busy_report([]), {"blocks": [], "busy_minutes": 0})


if __name__ == "__main__":
    unittest.main()
