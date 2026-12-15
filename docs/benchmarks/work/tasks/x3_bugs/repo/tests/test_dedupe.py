import unittest

from toolkit import dedupe


class TestDedupe(unittest.TestCase):
    def test_first_row_wins(self):
        rows = [{"name": "Ana", "email": "ana@x.io"}, {"name": "Ana B", "email": "ANA@x.io "}]
        self.assertEqual(dedupe.contact_names(rows), ["Ana"])

    def test_distinct(self):
        rows = [{"name": "Ana", "email": "ana@x.io"}, {"name": "Bo", "email": "bo@x.io"}]
        self.assertEqual(dedupe.contact_names(rows), ["Ana", "Bo"])

    def test_none(self):
        self.assertEqual(dedupe.contact_names([]), [])


if __name__ == "__main__":
    unittest.main()
