import unittest

from toolkit import csvfields


class TestCsvfields(unittest.TestCase):
    def test_quoted_comma(self):
        self.assertEqual(csvfields.parse_rows('name,age\n"Smith, J",42\n'), [{"name": "Smith, J", "age": "42"}])

    def test_plain(self):
        self.assertEqual(csvfields.parse_rows("a,b\n1,2\n"), [{"a": "1", "b": "2"}])

    def test_empty(self):
        self.assertEqual(csvfields.parse_rows(""), [])


if __name__ == "__main__":
    unittest.main()
