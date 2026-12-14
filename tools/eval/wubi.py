"""用两个 glimmer-cli 对照三套五笔重码。语料 TSV 第一列是中文，按字出现次数加权。"""

import argparse
import os
import re
import statistics
import subprocess
from collections import Counter, defaultdict
from pathlib import Path


def query(binary: Path, variant: str, codes: list[str]) -> dict[str, str]:
    output = subprocess.check_output(
        [binary.resolve(), "--config", os.devnull, "--scheme", "none", "--wubi", variant, *codes],
        env={**os.environ, "RUST_LOG": "error"},
        text=True,
    )
    first = dict(re.findall(r"^> ([a-z]+)\n[^\n]*\n +1\. (\S+)", output, re.M))
    if first.keys() != set(codes):
        raise ValueError(f"{variant} 缺少首选 {set(codes) - first.keys()}")
    times = sorted(
        round(float(t) * (1000 if unit == "ms" else 1))
        for t, unit in re.findall(r"lookup ([0-9.]+)(µs|ms)", output)
    )
    if len(times) != len(codes):
        raise ValueError("CLI 查询耗时格式不匹配")
    print(f"{binary} lookup 中位 {statistics.median(times)} µs，P95 {times[len(times)*95//100]} µs")
    return first


def evaluate(before: Path, after: Path, corpus: Path) -> None:
    with corpus.open(encoding="utf-8") as lines:
        counts = Counter(ch for line in lines for ch in line.split("\t")[0])
    for variant in ("86", "98", "xsj"):
        table = defaultdict(set)
        with Path(f"data/generated/wubi{variant}.tsv").open(encoding="utf-8") as lines:
            for line in lines:
                if not line.startswith("#"):
                    word, code, _ = line.rstrip().split("\t")
                    table[code].add(word)
        codes = [k for k, words in table.items() if len(words) > 1 or len(k) <= 2]
        print(variant, "三四码重码", sum(len(k) >= 3 for k in codes))
        old = query(before, variant, codes)
        new = query(after, variant, codes)
        changed = [k for k in codes if old[k] != new[k]]
        if new["fcu"] != "去" or any(len(k) <= 2 for k in changed):
            raise ValueError(f"{variant} 首选回归")
        # 只评估有多个单字的编码。每种编码独立计算，同一字可有简码和全码。
        groups = [k for k in codes if len(k) >= 3 and sum(len(w) == 1 for w in table[k]) >= 2]
        total = sum(counts[w] for k in groups for w in table[k])
        print("首选变化", len(changed), "其中四码", sum(len(k) == 4 for k in changed))
        for result in (old, new):
            hits = sum(counts[result[k]] for k in groups)
            print(f"单字重码 {len(groups)} 组，加权首选 {hits}/{total} ({hits/total:.2%})")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("corpus", type=Path)
    args = parser.parse_args()
    evaluate(args.before, args.after, args.corpus)
