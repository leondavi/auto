import unittest

from toolkit import paging


class HiddenPaging(unittest.TestCase):
    def test_first_page(self):
        self.assertEqual(paging.page_of(list(range(10)), 1, 3)["items"], [0, 1, 2])
    def test_helper_first(self):
        self.assertEqual(paging.page_bounds(1, 3, 10), (0, 3))
    def test_helper_last_partial(self):
        self.assertEqual(paging.page_bounds(4, 3, 10), (9, 10))
    def test_helper_past_end(self):
        self.assertEqual(paging.page_bounds(5, 3, 10), (10, 10))
    def test_last_page_items(self):
        self.assertEqual(paging.page_of(list(range(10)), 4, 3)["items"], [9])
