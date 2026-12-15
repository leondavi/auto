import unittest

from toolkit import slugs


class HiddenSlugs(unittest.TestCase):
    def test_punctuation(self):
        self.assertEqual(slugs.article_paths(["Hello, World!"]), ["/blog/hello-world"])
    def test_helper_spaces(self):
        self.assertEqual(slugs.slugify("a   b"), "a-b")
    def test_helper_symbols(self):
        self.assertEqual(slugs.slugify("  C++ & Rust!!  "), "c-rust")
    def test_helper_unchanged(self):
        self.assertEqual(slugs.slugify("Already-Fine"), "already-fine")
    def test_path_dashes(self):
        self.assertEqual(slugs.article_path("Q3 -- Results", "news"), "/news/q3-results")
