import unittest

from toolkit import paging


class TestPaging(unittest.TestCase):
    def test_first_page(self):
        self.assertEqual(paging.page_of(list(range(10)), 1, 3)["items"], [0, 1, 2])

    def test_page_count(self):
        self.assertEqual(paging.page_of(list(range(10)), 1, 3)["pages"], 4)

    def test_page_count_empty(self):
        self.assertEqual(paging.page_count(0, 20), 1)


if __name__ == "__main__":
    unittest.main()
