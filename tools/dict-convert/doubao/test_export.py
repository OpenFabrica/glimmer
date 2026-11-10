"""用合成二进制覆盖解码边界，不把产品词库放进测试。"""

from pathlib import Path
import struct
import tempfile
import unittest

from decoder import records, syllables
from export import export, weight


def sample_syllables(code="ni"):
    rows = [(0, 1, 0)] + [(ord(ch), index + 2, 0) for index, ch in enumerate(code)]
    rows.append((0, len(code) + 1, 1))
    nodes = b"".join(struct.pack("<BHH", *row) for row in rows)
    value = struct.pack("<I3sHHH", 1, b"\0\0\0", 7, 8, len(code))
    size = 64 + len(nodes) + len(value)
    return struct.pack("<16I", 11001, 1, 64, size, len(rows), 64, len(nodes),
                       1, 64 + len(nodes), len(value), 0, 0, 0, 0, 0, 0) + nodes + value


def sample_dictionary():
    value = struct.pack("<HIHH", 537, 0x10203040, 2, 0)
    nodes = b"".join(struct.pack("<HII", *row) for row in
                     [(0, 1, 0), (7, 2, 0), (0, 2, len(value))])
    inner = [0] * 14
    inner[12:14] = [1, 56]
    extra = struct.pack("<14I", *inner) + struct.pack("<HH", ord("你"), 0)
    size = 48 + len(nodes) + len(value) + len(extra)
    return struct.pack("<12I", 11002, 1, 48, size, 3, 48, len(nodes),
                       1, 48 + len(nodes), len(value), 48 + len(nodes) + len(value),
                       len(extra)) + nodes + value + extra


class DecoderTests(unittest.TestCase):
    def test_preserves_reading_and_raw_fields(self):
        canonical, aliases = syllables(sample_syllables())
        self.assertEqual(aliases, {7: {"ni"}})
        self.assertEqual(list(records(sample_dictionary(), canonical)),
                         [("你", "ni", 537, 0x10203040, (7,))])

    def test_truncated_source_rejected(self):
        with self.assertRaisesRegex(ValueError, "size mismatch"):
            list(records(sample_dictionary()[:-1], {7: "ni"}))

    def test_unknown_syllable_rejected(self):
        with self.assertRaisesRegex(ValueError, "unknown syllable"):
            list(records(sample_dictionary(), {}))

    def test_bad_character_index_rejected(self):
        data = bytearray(sample_dictionary())
        struct.pack_into("<H", data, 48 + 30 + 8, 1)
        with self.assertRaisesRegex(ValueError, "character index"):
            list(records(data, {7: "ni"}))

    def test_odd_word_size_rejected(self):
        data = bytearray(sample_dictionary())
        struct.pack_into("<H", data, 48 + 30 + 6, 1)
        with self.assertRaisesRegex(ValueError, "indices size"):
            list(records(data, {7: "ni"}))

    def test_bad_graph_rejected(self):
        data = bytearray(sample_dictionary())
        struct.pack_into("<I", data, 48 + 10 + 2, 0)
        with self.assertRaisesRegex(ValueError, "child range"):
            list(records(data, {7: "ni"}))

    def test_mapping_has_correct_direction_and_bounds(self):
        costs = range(65536)
        weights = [weight(cost, 100, 1_000_000) for cost in costs]
        self.assertEqual(weights[0], 1_000_000)
        self.assertEqual(weights[-1], 1)
        self.assertTrue(all(a >= b for a, b in zip(weights, weights[1:])))

    def test_incompatible_codes_preserved_in_full_export(self):
        for code, excluded, reason in [("A", [], "literal_code_records"),
                                       ("tei", ["tei"], "unsupported_syllable_records")]:
            with self.subTest(code=code), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                (root / "syllables").write_bytes(sample_syllables(code))
                (root / "dictionary").write_bytes(sample_dictionary())
                out = root / "export"
                manifest = export(root, out, exclude_syllables=excluded)
                self.assertEqual(manifest["counts"][reason], 1)
                self.assertIn(f"你\t{code}\t", (out / "doubao-all.tsv").read_text())
                self.assertNotIn("你", (out / "doubao.tsv").read_text())

    def test_umlaut_normalization_applies_before_excluding(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "syllables").write_bytes(sample_syllables("lue"))
            (root / "dictionary").write_bytes(sample_dictionary())
            reference = root / "reference.tsv"
            reference.write_text("你\tlve\t10\n", encoding="utf-8")
            result = export(root, root / "export", exclude=[reference])
            self.assertEqual(result["counts"]["excluded_records"], 1)

    def test_exports_all_formats_and_excludes_only_compatibility_rows(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            resources = root / "resources"
            resources.mkdir()
            (resources / "syllables").write_bytes(sample_syllables())
            (resources / "dictionary").write_bytes(sample_dictionary())
            reference = root / "reference.tsv"
            reference.write_text("你\tni\t50\n", encoding="utf-8")
            out = root / "export"
            manifest = export(resources, out, exclude=[reference])
            self.assertEqual(manifest["counts"]["raw_records"], 1)
            self.assertEqual(manifest["counts"]["excluded_records"], 1)
            self.assertIn("你\tni\t537\t270544960\t7", (out / "doubao-raw.tsv").read_text())
            self.assertNotIn("你", (out / "doubao.tsv").read_text())
            self.assertIn("columns: [text, code, weight]", (out / "doubao.dict.yaml").read_text())
            with self.assertRaises(FileExistsError):
                export(resources, out)
            self.assertTrue((out / "manifest.json").is_file())

    def test_failed_export_removes_partial_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "syllables").write_bytes(sample_syllables())
            data = bytearray(sample_dictionary())
            struct.pack_into("<H", data, 48 + 30 + 8, 5)
            (root / "dictionary").write_bytes(data)
            out = root / "export"
            with self.assertRaises(ValueError):
                export(root, out)
            self.assertFalse(out.exists())


if __name__ == "__main__":
    unittest.main()
