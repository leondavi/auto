import unittest

from toolkit import versions


class HiddenVersions(unittest.TestCase):
    def test_latest_numeric(self):
        self.assertEqual(versions.latest(["1.9.0", "1.10.0", "1.2.3"]), "1.10.0")
    def test_helper_shorter_older(self):
        self.assertEqual(versions.compare_versions("1.2", "1.2.1"), -1)
    def test_helper_padding_equal(self):
        self.assertEqual(versions.compare_versions("1.2", "1.2.0"), 0)
    def test_helper_numeric(self):
        self.assertEqual(versions.compare_versions("2.0.10", "2.0.9"), 1)
    def test_sort_mixed(self):
        self.assertEqual(versions.sort_versions(["1.10", "1.2.1", "1.2"]), ["1.2", "1.2.1", "1.10"])
