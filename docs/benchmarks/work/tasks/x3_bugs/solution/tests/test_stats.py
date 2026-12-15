import unittest

from toolkit import stats


class TestStats(unittest.TestCase):
    def test_median_even(self):
        self.assertEqual(stats.latency_summary([1, 2, 3, 4])["p50"], 2.5)

    def test_constant(self):
        self.assertEqual(stats.latency_summary([5, 5, 5])["p90"], 5)

    def test_max(self):
        self.assertEqual(stats.latency_summary([1, 2, 3])["max"], 3)


if __name__ == "__main__":
    unittest.main()
