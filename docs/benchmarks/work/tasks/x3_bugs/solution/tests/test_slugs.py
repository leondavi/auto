import unittest

from toolkit import slugs


class TestSlugs(unittest.TestCase):
    def test_punctuation(self):
        self.assertEqual(slugs.article_paths(["Hello, World!"]), ["/blog/hello-world"])

    def test_section(self):
        self.assertEqual(slugs.article_path("plain", "news"), "/news/plain")

    def test_no_titles(self):
        self.assertEqual(slugs.article_paths([]), [])


if __name__ == "__main__":
    unittest.main()
