"""导出豆包主拼音词库：原始字段 TSV、Glimmer TSV、Rime 码表及校验清单。"""

import argparse
from collections import Counter
from contextlib import ExitStack
import hashlib
import json
import math
from pathlib import Path
import shutil
import sys

from decoder import find_resource, header, records, require, syllables


def weight(cost, scale, anchor):
    """单调反转代价为兼容权重；是实验映射，不是豆包原始词频。"""
    return max(1, round(anchor * math.exp(-cost / scale)))


def describe(path):
    return {"file": path.name, "bytes": path.stat().st_size,
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}


def export(root, out, scale=100.0, anchor=1_000_000, exclude=(), exclude_syllables=()):
    require(math.isfinite(scale) and scale > 0, "scale must be finite and positive")
    require(1 <= anchor <= 0xFFFFFFFF, "anchor must fit positive u32")
    source = find_resource(root, 11002)
    syllable_source = find_resource(root, 11001)
    data = source.read_bytes()
    syllable_data = syllable_source.read_bytes()
    canonical, aliases = syllables(syllable_data)
    version = header(data, 11002, 12)[1]
    excluded = set()
    for path in exclude:
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.strip() and not line.startswith("#"):
                columns = line.split("\t")
                require(len(columns) >= 2, f"invalid reference TSV: {path}")
                excluded.add((columns[0], compatible_pinyin(columns[1])))
    # 只写新目录；解析失败时移除本次创建的半成品，已有文件不受影响。
    out.mkdir(parents=True, exist_ok=False)
    try:
        counts = Counter()
        words = set()
        pairs = set()
        with ExitStack() as stack:
            raw, all_codes, glimmer, rime = [stack.enter_context((out / name).open("w", encoding="utf-8", newline="\n"))
                                           for name in ("doubao-raw.tsv", "doubao-all.tsv", "doubao.tsv", "doubao.dict.yaml")]
            raw.write("# text\tpinyin\tcost_u16\tattributes_u32\tsyllable_ids\n")
            all_codes.write("# 词\t原始编码（含字母/数字 ID）\t兼容权重\n")
            glimmer.write("# 词\t拼音\t兼容权重（实验映射，非原始词频）\n")
            rime.write(f'# Rime dictionary\n---\nname: doubao\nversion: "{version}"\n'
                       'sort: by_weight\nuse_preset_vocabulary: false\n'
                       'columns: [text, code, weight]\n...\n')
            for text, pinyin, cost, attributes, ids in records(data, canonical):
                raw.write(f"{text}\t{pinyin}\t{cost}\t{attributes}\t{','.join(map(str, ids))}\n")
                counts["raw_records"] += 1
                words.add(text)
                pair = (text, pinyin)
                require(pair not in pairs, "duplicate word and reading")
                pairs.add(pair)
                frequency = weight(cost, scale, anchor)
                all_codes.write(f"{text}\t{pinyin}\t{frequency}\n")
                if any(not token.isalpha() or not token.islower() for token in pinyin.split()):
                    counts["literal_code_records"] += 1
                    continue
                pinyin = compatible_pinyin(pinyin)
                if set(pinyin.split()) & set(exclude_syllables):
                    counts["unsupported_syllable_records"] += 1
                    continue
                pair = (text, pinyin)
                if pair in excluded:
                    counts["excluded_records"] += 1
                    continue
                row = f"{text}\t{pinyin}\t{frequency}\n"
                glimmer.write(row)
                rime.write(row)
                counts["exported_records"] += 1
                counts["syllable_character_mismatch"] += len(ids) != len(text)
        (out / "syllables.json").write_text(json.dumps(
            {ident: {"canonical": canonical[ident], "aliases": sorted(names)}
             for ident, names in sorted(aliases.items())}, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        manifest = {
            "scope": "type 11002 main pinyin dictionary only; not bigram, cloud or user dictionary",
            "version": version, "source": describe(source),
            "syllable_source": describe(syllable_source),
            "counts": dict(counts), "unique_words": len(words),
            "unique_word_readings": len(pairs), "syllable_ids": len(canonical),
            "weight_mapping": {"formula": "max(1, round(anchor * exp(-cost / scale)))",
                               "scale": scale, "anchor": anchor,
                               "meaning": "experimental compatibility weight, not observed frequency"},
            "excluded_reference_tsvs": [describe(path) for path in exclude],
            "excluded_syllables": sorted(exclude_syllables),
            "files": [describe(path) for path in sorted(out.iterdir())],
        }
        (out / "manifest.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        return manifest
    except BaseException:
        shutil.rmtree(out)
        raise


def compatible_pinyin(pinyin):
    return " ".join({"lue": "lve", "nue": "nve"}.get(token, token)
                    for token in pinyin.split())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--resources", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path, help="新目录，不覆盖已有文件")
    parser.add_argument("--frequency-scale", type=float, default=100.0)
    parser.add_argument("--frequency-anchor", type=int, default=1_000_000)
    parser.add_argument("--exclude", action="append", type=Path, default=[], help="兼容词表排除已有词和读音；原始表仍完整保留")
    parser.add_argument("--exclude-syllable", action="append", default=[], help="目标引擎不支持的音节；原始表和全编码表仍完整保留")
    args = parser.parse_args()
    try:
        manifest = export(args.resources, args.out, args.frequency_scale,
                          args.frequency_anchor, args.exclude, args.exclude_syllable)
    except (OSError, ValueError) as error:
        parser.exit(1, f"export failed: {error}\n")
    json.dump(manifest, sys.stdout, ensure_ascii=False, indent=2)
    print()


if __name__ == "__main__":
    main()
