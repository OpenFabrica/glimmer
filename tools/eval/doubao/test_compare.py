"""CLI 摘要计分口径：保留不可解析输入，避免把总数当准确率分母。"""

import unittest

from compare import metrics


class MetricsTests(unittest.TestCase):
    def test_unparsable_inputs_are_explicit(self):
        report = ("句子   199 条  首选 9.6%  整句候选 9.6%  字准确率 17.2%\n"
                  "查询平均 206.4 ms，最慢 1790.1 ms\n其中 2 条拼音切不动\n")
        result = metrics(report)
        self.assertEqual(result["cases"], 199)
        self.assertEqual(result["evaluated"], 197)
        self.assertEqual(result["unparsable"], 2)
        self.assertEqual(result["top1_percent"], 9.6)
        self.assertEqual(result["top1_hits"], 19)

    def test_clean_report_uses_all_inputs(self):
        report = ("句子 48 条 首选 93.8% 整句候选 93.8% 字准确率 96.8%\n"
                  "查询平均 24.2 ms，最慢 93.5 ms\n")
        result = metrics(report)
        self.assertEqual(result["evaluated"], 48)
        self.assertEqual(result["unparsable"], 0)
        self.assertEqual(result["top1_hits"], 45)

    def test_incomplete_report_does_not_become_success(self):
        with self.assertRaises(ValueError):
            metrics("loading model")

    def test_half_even_boundary_keeps_the_unique_hit_count(self):
        report = ("句子 48 条 首选 56.2% 整句候选 56.2% 字准确率 71.6%\n"
                  "查询平均 150.0 ms，最慢 900.0 ms\n")
        self.assertEqual(metrics(report)["top1_hits"], 27)


if __name__ == "__main__":
    unittest.main()
