import unittest

from toolkit import versions


class TestVersions(unittest.TestCase):
    def test_latest_numeric(self):
        self.assertEqual(versions.latest(["1.9.0", "1.10.0", "1.2.3"]), "1.10.0")

    def test_latest_simple(self):
        self.assertEqual(versions.latest(["0.1", "0.2"]), "0.2")

    def test_sort(self):
        self.assertEqual(versions.sort_versions(["2.0.0", "1.0.0"]), ["1.0.0", "2.0.0"])


if __name__ == "__main__":
    unittest.main()
