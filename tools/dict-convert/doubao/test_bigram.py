"""合成 UID 和六组模型数据，验证无真实词库依赖的迁移路径。"""

import json
from pathlib import Path
import struct
import tempfile
import unittest

from bigram import export, tables, vocabulary


def main_dictionary():
    values = struct.pack("<HIHH", 400, 7, 2, 0) + struct.pack("<HIHH", 500, 8, 2, 1)
    nodes = b"".join(struct.pack("<HII", *row) for row in
                     [(0, 1, 0), (1, 3, 0), (2, 3, 10), (0, 3, 20)])
    inner = [0] * 14
    inner[6:8] = [9, 56]
    inner[12:14] = [2, 92]
    extra = struct.pack("<14I", *inner) + struct.pack("<9I", *([0] * 8 + [10]))
    extra += struct.pack("<4H", ord("你"), 0, ord("好"), 1)
    total = 48 + len(nodes) + len(values) + len(extra)
    return struct.pack("<12I", 11002, 1, 48, total, 4, 48, len(nodes),
                       2, 48 + len(nodes), len(values), 48 + len(nodes) + len(values),
                       len(extra)) + nodes + values + extra


def model(target=8, sentence_score=750):
    payloads = [struct.pack("<I", (600 << 20) | target),
                struct.pack("<IH", 8, (2 << 12) | 700),
                struct.pack("<IIH", 8, 7, (3 << 12) | 800),
                struct.pack("<I", (900 << 20) | 8),
                struct.pack("<II", 8, (800 << 20) | 7),
                struct.pack("<I", (sentence_score << 20) | 8)]
    nodes = b"".join(struct.pack("<6I", *([0 if uid <= 7 else 1] * 6)) for uid in range(10))
    fields = [11003, 1, 108, 0, 10, 108, len(nodes), 0, 0, 0, 1362, 520]
    offset = 108 + len(nodes)
    fields[7:10] = [1, offset, len(payloads[0])]
    offset += len(payloads[0])
    for data in payloads[1:]:
        fields.extend([1, offset, len(data)])
        offset += len(data)
    fields[3] = offset
    return struct.pack("<27I", *fields) + nodes + b"".join(payloads)


class BigramTests(unittest.TestCase):
    def test_uid_lookup_checks_attributes(self):
        words, count = vocabulary(main_dictionary())
        self.assertEqual(count, 9)
        self.assertEqual(words[7], ("你", 400))
        self.assertEqual(words[8], ("好", 500))
        data = bytearray(main_dictionary())
        struct.pack_into("<I", data, 48 + 40 + 2, 99)
        with self.assertRaisesRegex(ValueError, "attribute mismatch"):
            vocabulary(data)

    def test_all_six_groups_preserve_field_meanings(self):
        groups = dict(tables(model(), 9))
        self.assertEqual(groups["basic"], [(7, 8, 600, 0, 0)])
        self.assertEqual(groups["regulate"], [(7, 8, 700, 2, 0)])
        self.assertEqual(groups["regulate-trigram"], [(7, 7, 800, 3, 8)])
        self.assertEqual(groups["association-trigram"], [(7, 7, 800, 0, 8)])
        self.assertEqual(groups["sentence"], [(7, 8, -250, 0, 0)])

    def test_bad_layout_fails(self):
        with self.assertRaisesRegex(ValueError, "count or node"):
            list(tables(model(), 10))
        with self.assertRaisesRegex(ValueError, "size mismatch"):
            list(tables(model()[:-1], 9))

    def test_raw_and_compatibility_model_export(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "main").write_bytes(main_dictionary())
            (root / "model").write_bytes(model())
            out = root / "out"
            result = export(root, out)
            self.assertEqual(result["model_pairs"], 1)
            self.assertEqual(len(result["table_rows"]), 6)
            self.assertIn("你\t好\t", (out / "lm-bigram.tsv").read_text())
            self.assertIn("7\t8\t-250\t0\t0", (out / "raw-sentence.tsv").read_text())
            manifest = json.loads((out / "manifest.json").read_text())
            self.assertIn("synthetic", manifest["mapping"]["meaning"])
            with self.assertRaises(FileExistsError):
                export(root, out)

    def test_unknown_uid_removes_partial_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "main").write_bytes(main_dictionary())
            (root / "model").write_bytes(model(target=9))
            with self.assertRaisesRegex(ValueError, "unknown UID"):
                export(root, root / "out")
            self.assertFalse((root / "out").exists())


if __name__ == "__main__":
    unittest.main()
