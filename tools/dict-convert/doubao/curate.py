"""从已导出的豆包主表中筛选当前词库缺失、已有语料计数支持的短词。"""

import argparse
from collections import Counter
import json
import hashlib
from pathlib import Path
import re

from export import compatible_pinyin, describe


def corpus_counts(paths, candidates, limits, tokenized=()):
    observed, documented, samples = [], [], []
    prefixes = {}
    for text in candidates:
        prefixes.setdefault(text[:2], set()).add(len(text))
    for path, limit in zip(paths, limits):
        counts, documents = Counter(), Counter()
        digest = hashlib.sha256()
        size = lines = 0
        with path.open("rb") as stream:
            for raw in stream:
                digest.update(raw)
                size += len(raw)
                lines += 1
                tokens = raw.decode("utf-8").split()
                text = "".join(tokens)
                found = set()
                if path in tokenized:
                    for word in tokens:
                        if word in candidates:
                            counts[word] += 1
                            found.add(word)
                else:
                    for start in range(len(text) - 1):
                        for length in prefixes.get(text[start:start + 2], ()):
                            word = text[start:start + length]
                            if len(word) == length and word in candidates:
                                counts[word] += 1
                                found.add(word)
                documents.update(found)
                if lines >= limit:
                    break
        observed.append(counts)
        documented.append(documents)
        samples.append({"file": str(path), "lines": lines, "bytes": size,
                        "sample_sha256": digest.hexdigest(),
                        "matching": "whitespace tokens" if path in tokenized else "substrings"})
    return observed, documented, samples


def select(source, references, frequencies, minimum=100, max_chars=5,
           corpora=(), limits=(), minimum_documents=20, tokenized=()):
    existing = set()
    for path in references:
        for line in path.read_text(encoding="utf-8").splitlines():
            if line and not line.startswith("#"):
                existing.add(line.split("\t")[0])
    counts = {}
    for line in frequencies.read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            text, value = line.split("\t")
            counts[text] = int(value)
    chosen = {}
    reasons = Counter()
    with source.open(encoding="utf-8") as stream:
        for line in stream:
            if not line.strip() or line.startswith("#"):
                continue
            text, pinyin, raw_cost, *_ = line.rstrip("\n").split("\t")
            if text in existing:
                reasons["existing_text"] += 1
            elif not re.fullmatch(r"[\u4e00-\u9fff]{2," + str(max_chars) + "}", text):
                reasons["length_or_characters"] += 1
            elif any(not re.fullmatch("[a-z]+", token) or token in ("fiao", "tei")
                     for token in pinyin.split()):
                reasons["unsupported_reading"] += 1
            else:
                reading = compatible_pinyin(pinyin)
                cost = int(raw_cost)
                if text not in chosen or cost < chosen[text][1]:
                    chosen[text] = (reading, cost, counts.get(text, 0))
    occurrences, documents, samples = corpus_counts(corpora, chosen, limits, tokenized)
    selected = {}
    for text, (reading, cost, count) in chosen.items():
        supported = len(documents) >= 2 and all(c[text] >= minimum_documents for c in documents)
        if count >= minimum or supported:
            occurrence_count = sum(c[text] for c in occurrences)
            selected[text] = (reading, cost, max(count, occurrence_count),
                              count, [c[text] for c in documents])
        else:
            reasons["insufficient_evidence"] += 1
    return selected, reasons, samples


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True, help="doubao-raw.tsv")
    parser.add_argument("--reference", type=Path, action="append", required=True)
    parser.add_argument("--frequencies", type=Path, required=True, help="已有语料 lm-unigram.tsv")
    parser.add_argument("--minimum", type=int, default=100)
    parser.add_argument("--max-chars", type=int, default=5)
    parser.add_argument("--corpus", type=Path, action="append", default=[])
    parser.add_argument("--line-limit", type=int, action="append", default=[])
    parser.add_argument("--minimum-documents", type=int, default=20)
    parser.add_argument("--tokenized-corpus", type=Path, action="append", default=[], help="已有空格分词的语料，只计完整 token，避免跨词子串")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.minimum < 1 or not 2 <= args.max_chars <= 8 or args.minimum_documents < 1:
        parser.error("minimum must be positive and max-chars must be 2..8")
    if len(args.corpus) != len(args.line_limit) or any(n < 1 for n in args.line_limit):
        parser.error("each corpus needs one positive --line-limit")
    if not set(args.tokenized_corpus).issubset(args.corpus):
        parser.error("tokenized corpora must also be supplied with --corpus")
    chosen, reasons, samples = select(args.source, args.reference, args.frequencies,
                                     args.minimum, args.max_chars, args.corpus,
                                     args.line_limit, args.minimum_documents, args.tokenized_corpus)
    args.out.mkdir(parents=True, exist_ok=False)
    added_rows = []
    with (args.out / "selected.tsv").open("w", encoding="utf-8") as words, (args.out / "audit.tsv").open("w", encoding="utf-8") as audit:
        words.write("# 词\t拼音\t已有语料计数\n")
        audit.write("# 词\t拼音\t原始代价\t权重\t参考词计数\t各样本行文档频次\n")
        for text, (pinyin, cost, count, reference_count, document_counts) in sorted(chosen.items()):
            words.write(f"{text}\t{pinyin}\t{count}\n")
            added_rows.append(f"{text}\t{pinyin}\t{count}\n")
            audit.write(f"{text}\t{pinyin}\t{cost}\t{count}\t{reference_count}\t{','.join(map(str,document_counts))}\n")
    # 第一份 reference 是主库；其他 reference 只代表当前启用的领域，不能隐式用所有领域挡掉新词。
    merged = args.reference[0].read_text(encoding="utf-8").rstrip("\n") + "\n" + "".join(added_rows)
    (args.out / "dict.tsv").write_text(merged, encoding="utf-8")
    manifest = {"source": describe(args.source), "references": [describe(p) for p in args.reference],
                "frequencies": describe(args.frequencies), "minimum": args.minimum,
                "max_chars": args.max_chars, "selected_words": len(chosen),
                "corpus_samples": samples, "minimum_documents": args.minimum_documents,
                "policy": "first reference is primary dictionary; new short text only; reference count >= minimum OR document count >= minimum in each of at least two corpora; weight = max(reference token count, sample substring occurrences); one minimum-cost reading",
                "rejected_records": dict(reasons), "files": [describe(p) for p in sorted(args.out.iterdir())]}
    (args.out / "manifest.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(manifest, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
