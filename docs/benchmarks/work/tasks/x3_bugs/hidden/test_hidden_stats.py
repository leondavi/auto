import unittest

from toolkit import stats


class HiddenStats(unittest.TestCase):
    def test_median_even(self):
        self.assertEqual(stats.latency_summary([1, 2, 3, 4])["p50"], 2.5)
    def test_helper_quartile(self):
        self.assertEqual(stats.percentile([10, 20, 30], 25), 15.0)
    def test_helper_ends(self):
        self.assertEqual(stats.percentile([5, 1, 3], 100), 5)
        self.assertEqual(stats.percentile([1, 2, 3, 4], 0), 1)
    def test_helper_single(self):
        self.assertEqual(stats.percentile([7], 50), 7)
    def test_p90(self):
        self.assertEqual(stats.latency_summary([10, 20, 30, 40, 50])["p90"], 46.0)
