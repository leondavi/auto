import unittest

from toolkit import csvfields


class HiddenCsvfields(unittest.TestCase):
    def test_quoted_comma(self):
        self.assertEqual(csvfields.parse_rows('name,age\n"Smith, J",42\n'), [{"name": "Smith, J", "age": "42"}])
    def test_helper_escaped_quotes(self):
        self.assertEqual(csvfields.split_fields('"say ""hi""",2'), ['say "hi"', "2"])
    def test_helper_empty_fields(self):
        self.assertEqual(csvfields.split_fields("a,,c"), ["a", "", "c"])
    def test_helper_quoted_commas(self):
        self.assertEqual(csvfields.split_fields('"x,y,z",1'), ["x,y,z", "1"])
    def test_two_quoted(self):
        self.assertEqual(csvfields.parse_rows('a,b\n"1,5","x, y"\n'), [{"a": "1,5", "b": "x, y"}])
