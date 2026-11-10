"""筛词依赖独立证据，不把跨分词边界的高频子串当新词。"""

from pathlib import Path
import tempfile
import unittest

from curate import select


class CurateTests(unittest.TestCase):
    def prepare(self, root, source, counts="", reference=""):
        paths = [root / name for name in ("raw.tsv", "counts.tsv", "reference.tsv")]
        for path, content in zip(paths, (source, counts, reference)):
            path.write_text(content, encoding="utf-8")
        return paths

    def test_existing_text_is_not_reintroduced_with_a_new_reading(self):
        with tempfile.TemporaryDirectory() as directory:
            raw, counts, reference = self.prepare(Path(directory), "重试\tzhong shi\t100\n", "重试\t200\n", "重试\tchong shi\t200\n")
            chosen, _, _ = select(raw, [reference], counts)
            self.assertEqual(chosen, {})

    def test_reference_counts_and_best_source_reading(self):
        with tempfile.TemporaryDirectory() as directory:
            raw, counts, reference = self.prepare(Path(directory), "重试\tzhong shi\t900\n重试\tchong shi\t300\n", "重试\t200\n")
            chosen, _, _ = select(raw, [reference], counts)
            self.assertEqual(chosen["重试"][:4], ("chong shi", 300, 200, 200))

    def test_unknown_reference_word_can_use_two_corpora(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            raw, counts, reference = self.prepare(root, "新词\txin ci\t500\n")
            first, second = root / "first.txt", root / "second.txt"
            first.write_text("这是 新词\n新词 很好\n")
            second.write_text("这个新词不错\n新词能够使用\n")
            chosen, _, samples = select(raw, [reference], counts, corpora=[first, second], limits=[2, 2], minimum_documents=2, tokenized=[first])
            self.assertEqual(chosen["新词"][2:], (4, 0, [2, 2]))
            self.assertEqual(samples[0]["matching"], "whitespace tokens")

    def test_repeated_occurrences_do_not_replace_document_support(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            raw, counts, reference = self.prepare(root, "新词\txin ci\t500\n")
            paths = [root / name for name in ("a.txt", "b.txt")]
            for path in paths:
                path.write_text("新词 " * 20 + "\n")
            chosen, _, _ = select(raw, [reference], counts, corpora=paths, limits=[1, 1], minimum_documents=2)
            self.assertEqual(chosen, {})

    def test_cross_token_substrings_are_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            raw, counts, reference = self.prepare(root, "个不\tge bu\t500\n")
            paths = [root / name for name in ("a.txt", "b.txt")]
            for path in paths:
                path.write_text("这 个 不 是\n这 个 不 是\n")
            chosen, _, _ = select(raw, [reference], counts, corpora=paths, limits=[2, 2], minimum_documents=2, tokenized=[paths[0]])
            self.assertEqual(chosen, {})


if __name__ == "__main__":
    unittest.main()
