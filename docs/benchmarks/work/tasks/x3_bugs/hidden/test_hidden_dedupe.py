import unittest

from toolkit import dedupe


class HiddenDedupe(unittest.TestCase):
    def test_first_row_wins(self):
        rows = [{"name": "Ana", "email": "ana@x.io"}, {"name": "Ana B", "email": "ANA@x.io "}]
        self.assertEqual(dedupe.contact_names(rows), ["Ana"])
    def test_helper_keeps_first_in_order(self):
        rows = [{"id": 1, "v": "a"}, {"id": 2, "v": "b"}, {"id": 3, "v": "c"}, {"id": 2, "v": "d"}]
        self.assertEqual(dedupe.unique_by(rows, key=lambda r: r["id"]), rows[:3])
    def test_helper_no_key(self):
        self.assertEqual(dedupe.unique_by(["x", "y", "x", "z"]), ["x", "y", "z"])
    def test_order_of_first(self):
        rows = [{"name": "Cy", "email": "c@x.io"}, {"name": "Ana", "email": "a@x.io"}, {"name": "Cyrus", "email": "C@x.io"},
                {"name": "Bo", "email": "b@x.io"}, {"name": "A.", "email": "a@x.io"}]
        self.assertEqual(dedupe.contact_names(rows), ["Cy", "Ana", "Bo"])
