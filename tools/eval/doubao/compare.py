"""顺序对比当前模型、只加词库、替换二元模型、概率混合；冻结输入，不学习。"""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import subprocess


def fingerprint(path):
    return {"path": str(path), "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
            "bytes": path.stat().st_size}


def metrics(text):
    overall = re.search(r"句子\s+(\d+)\s+条\s+首选\s+([\d.]+)%.*?字准确率\s+([\d.]+)%", text)
    timing = re.search(r"查询平均\s+([\d.]+) ms，最慢\s+([\d.]+) ms", text)
    if not overall or not timing:
        raise ValueError("CLI evaluation summary missing")
    failed = re.search(r"其中 (\d+) 条拼音切不动", text)
    unparsable = int(failed[1]) if failed else 0
    evaluated = int(overall[1]) - unparsable
    # CLI 百分比保留一位；只有计数区间唯一时才还原整数，大样本不猜计数。
    low = max(0, math.ceil((float(overall[2]) - 0.05) * evaluated / 100 - 1e-9))
    high = min(evaluated, math.floor((float(overall[2]) + 0.05) * evaluated / 100 + 1e-9))
    possible = [n for n in range(low, high + 1)
                if f"{n * 100 / evaluated:.1f}" == overall[2]] if high - low <= 2 and evaluated else []
    return {"cases": int(overall[1]), "top1_percent": float(overall[2]),
            "evaluated": evaluated, "unparsable": unparsable,
            "top1_hits": possible[0] if len(possible) == 1 else None,
            "position_character_percent": float(overall[3]),
            "mean_ms": float(timing[1]), "max_ms": float(timing[2])}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, default=Path("target/release/glimmer-cli"))
    parser.add_argument("--migrated-lm", type=Path, required=True)
    parser.add_argument("--lexicon", type=Path, required=True)
    parser.add_argument("--base-lm", type=Path, default=Path("data/generated/lm.qj"))
    parser.add_argument("--weight", type=float, default=0.2)
    parser.add_argument("--fixture", type=Path, action="append")
    parser.add_argument("--out", type=Path, required=True, help="新目录，不覆盖已有结果")
    args = parser.parse_args()
    fixtures = args.fixture or [Path("tools/eval/doubao/diagnostic.tsv"), Path("tools/eval/doubao/docs-199.tsv")]
    domains = [Path(f"data/generated/dicts/{name}.qj") for name in
               ("idioms", "it_computing", "law", "finance", "animals", "ai")]
    files = [args.cli, args.migrated_lm, args.lexicon, args.base_lm,
             Path("data/generated/dict.qj"), Path("data/model/model.qjm"), *domains, *fixtures]
    inputs = [fingerprint(path) for path in files]
    args.out.mkdir(parents=True, exist_ok=False)
    config = args.out / "offline.toml"
    config.write_text('[general]\nscheme = "pinyin"\n[predict]\nenabled = false\n[model]\nenabled = false\n', encoding="utf-8")
    base = [str(args.cli.resolve()), "--config", str(config), "--dict", "data/generated/dict.qj",
            "--neural", "data/model/model.qjm", "--lm", str(args.base_lm), "--misses", "20"]
    for path in domains:
        base += ["--extra-dict", str(path)]
    commands, results = [], {}
    for index, fixture in enumerate(fixtures):
        for variant in ("current", "dict-only", "replace", "mix"):
            for typo in (False, True):
                name = f"{index}-{fixture.stem}-{variant}-" + ("typos" if typo else "clean")
                command = base + ["--eval-text", str(fixture)]
                if variant != "current":
                    command += ["--extra-dict", str(args.lexicon)]
                if variant == "replace":
                    command[command.index("--lm") + 1] = str(args.migrated_lm)
                if variant == "mix":
                    command += ["--lm-mix", str(args.migrated_lm), "--lm-mix-weight", str(args.weight)]
                if typo:
                    command += ["--eval-typos"]
                commands.append({"name": name, "command": command})
                (args.out / "commands.json").write_text(json.dumps(commands, ensure_ascii=False, indent=2) + "\n")
                with (args.out / (name + ".txt")).open("w") as stdout, (args.out / (name + ".log")).open("w") as stderr:
                    subprocess.run(command, stdout=stdout, stderr=stderr, check=True, timeout=600,
                                   env={**os.environ, "RUST_LOG": "info"})
                results[name] = metrics((args.out / (name + ".txt")).read_text())
                (args.out / "results.json").write_text(json.dumps(
                    {"inputs": inputs, "secondary_weight": args.weight, "results": results},
                    ensure_ascii=False, indent=2) + "\n")
                print(name, results[name], flush=True)


if __name__ == "__main__":
    main()
