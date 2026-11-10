"""解码 sys_bigram 的 UID 分组表，保留原始分数并生成实验性计数模型。"""

import argparse
from collections import Counter
from contextlib import ExitStack
import json
from pathlib import Path
import shutil
import struct

from decoder import find_resource, header, require, section
from export import describe, weight


# 各 UID 节点有六个区间起点；分数含义不同，独立保存，不混加。
TABLES = [("basic", 7, 4), ("regulate", 12, 6), ("regulate-trigram", 15, 10),
          ("association", 18, 4), ("association-trigram", 21, 8), ("sentence", 24, 4)]


def vocabulary(data):
    fields = header(data, 11002, 12)
    extra = section(data, fields[10], fields[11])
    require(len(extra) >= 56, "truncated inner dictionary")
    inner = struct.unpack_from("<14I", extra)
    chars = [code for code, _ in struct.iter_unpack("<HH", section(extra, inner[13], inner[12] * 4))]
    offsets = list(struct.unpack(f"<{inner[6]}I", section(extra, inner[7], inner[6] * 4)))
    values = section(data, fields[8], fields[9])
    words = {3: ("，", 100), 4: ("。", 100), 5: ("？", 100), 6: ("！", 100)}
    for uid, offset in enumerate(offsets[7:], 7):
        require(offset + 8 <= len(values), "UID offset outside values")
        cost, attributes, size = struct.unpack_from("<HIH", values, offset)
        require(size > 0 and size % 2 == 0, "invalid UID word size")
        indices = struct.unpack(f"<{size // 2}H", section(values, offset + 8, size))
        require(all(i < len(chars) for i in indices), "invalid UID character index")
        require(attributes & 0xFFFFF == uid, "UID attribute mismatch")
        text = struct.pack(f"<{len(indices)}H", *(chars[i] for i in indices)).decode("utf-16le")
        require(not any(c in text for c in "\t\n\r\0"), "UID word not representable in TSV")
        words[uid] = (text, cost)
    return words, len(offsets)


def tables(data, expected_uids):
    fields = header(data, 11003, 27)
    require(fields[4] == expected_uids + 1 and fields[6] == fields[4] * 24,
            "UID count or node width mismatch")
    nodes = list(struct.iter_unpack("<6I", section(data, fields[5], fields[6])))
    cursor = fields[5] + fields[6]
    for column, (name, index, width) in enumerate(TABLES):
        count, offset, size = fields[index:index + 3]
        require(size == count * width and offset == cursor, "invalid bigram table layout")
        cursor += size
        raw = section(data, offset, size)
        require(nodes[0][column] == 0 and nodes[-1][column] == count, "invalid table sentinel")
        rows = []
        for uid in range(len(nodes) - 1):
            start, end = nodes[uid][column], nodes[uid + 1][column]
            require(start <= end <= count, "invalid table range")
            for pos in range(start, end):
                item = raw[pos * width:(pos + 1) * width]
                if width == 4:
                    value = struct.unpack_from("<I", item)[0]
                    target, score = value & 0xFFFFF, value >> 20
                    if name == "sentence":
                        score -= 1000
                    rows.append((uid, target, score, 0, 0))
                elif width == 6:
                    target, value = struct.unpack_from("<IH", item)
                    rows.append((uid, target, value & 0xFFF, value >> 12, 0))
                elif width == 10:
                    previous, target, value = struct.unpack_from("<IIH", item)
                    rows.append((uid, target, value & 0xFFF, value >> 12, previous))
                else:
                    previous, value = struct.unpack_from("<II", item)
                    rows.append((uid, value & 0xFFFFF, value >> 20, 0, previous))
        yield name, rows
    require(cursor == len(data), "unaccounted bigram bytes")


def export(resources, out, scale=100.0, anchor=100_000_000):
    # 重用权重参数校验；权重是合成计数，不能标为原始语料频次。
    import math
    require(math.isfinite(scale) and scale > 0 and 1 <= anchor <= 0xFFFFFFFF,
            "invalid weight parameters")
    source = find_resource(resources, 11003)
    main_source = find_resource(resources, 11002)
    words, uid_count = vocabulary(main_source.read_bytes())
    data = source.read_bytes()
    out.mkdir(parents=True, exist_ok=False)
    try:
        counts = {}
        unique_pairs = {}
        unigrams = {}
        for text, cost in words.values():
            unigrams[text] = max(unigrams.get(text, 0), weight(cost, scale, anchor))
        with ExitStack() as stack:
            uid_file = stack.enter_context((out / "uids.tsv").open("w", encoding="utf-8"))
            uid_file.write("# UID\ttext\tcost_u16\n")
            for uid, (text, cost) in sorted(words.items()):
                uid_file.write(f"{uid}\t{text}\t{cost}\n")
            for name, rows in tables(data, uid_count):
                raw = stack.enter_context((out / f"raw-{name}.tsv").open("w", encoding="utf-8"))
                raw.write("# previous_UID\tnext_UID\traw_score\tflags\tmiddle_UID\n")
                for uid, target, score, flags, middle in rows:
                    require(uid in words and target in words and (middle == 0 or middle in words),
                            f"unknown UID in {name}")
                    raw.write(f"{uid}\t{target}\t{score}\t{flags}\t{middle}\n")
                    if name == "basic":
                        pair = (words[uid][0], words[target][0])
                        unique_pairs[pair] = max(unique_pairs.get(pair, 0), weight(score, scale, anchor))
                counts[name] = len(rows)
        totals = Counter()
        with (out / "lm-bigram.tsv").open("w", encoding="utf-8") as output:
            output.write("# previous\tnext\tsynthetic_count; basic score only\n")
            for (previous, target), count in sorted(unique_pairs.items()):
                output.write(f"{previous}\t{target}\t{count}\n")
                totals[previous] += count
        with (out / "lm-unigram.tsv").open("w", encoding="utf-8") as output:
            output.write("# word\tsynthetic_count; max(mapped unigram, outgoing sum)\n")
            for text, count in sorted(unigrams.items()):
                count = max(count, totals[text])
                require(count <= 0xFFFFFFFF, "context mass exceeds u32")
                output.write(f"{text}\t{count}\n")
        manifest = {"source": describe(source), "main_dictionary": describe(main_source),
                    "uid_count": uid_count, "decoded_uid_words": len(words), "table_rows": counts,
                    "model_words": len(unigrams), "model_pairs": len(unique_pairs),
                    "mapping": {"formula": "max(1, round(anchor * exp(-cost/scale)))",
                                "scale": scale, "anchor": anchor,
                                "meaning": "synthetic counts; not original corpus counts or exact Doubao probabilities",
                                "used_table": "basic", "duplicates": "max weight per textual pair",
                                "context_mass": "max(mapped unigram, outgoing bigram sum)"},
                    "files": [describe(path) for path in sorted(out.iterdir())]}
        (out / "manifest.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        return manifest
    except BaseException:
        shutil.rmtree(out)
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--resources", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--frequency-scale", type=float, default=100.0)
    parser.add_argument("--frequency-anchor", type=int, default=100_000_000)
    args = parser.parse_args()
    try:
        manifest = export(args.resources, args.out, args.frequency_scale, args.frequency_anchor)
    except (OSError, ValueError) as error:
        parser.exit(1, f"export failed: {error}\n")
    print(json.dumps(manifest, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
