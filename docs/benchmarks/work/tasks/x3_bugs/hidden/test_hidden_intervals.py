import unittest

from toolkit import intervals


class HiddenIntervals(unittest.TestCase):
    def test_blocks_sorted(self):
        self.assertEqual(intervals.busy_report([(540, 600), (480, 500)])["blocks"], [(480, 500), (540, 600)])
    def test_helper_unsorted_overlap(self):
        self.assertEqual(intervals.merge_intervals([(300, 480), (60, 320)]), [(60, 480)])
    def test_helper_touching(self):
        self.assertEqual(intervals.merge_intervals([(3, 5), (1, 3)]), [(1, 5)])
    def test_unsorted_minutes(self):
        self.assertEqual(intervals.busy_report([(300, 480), (60, 320)])["busy_minutes"], 420)
