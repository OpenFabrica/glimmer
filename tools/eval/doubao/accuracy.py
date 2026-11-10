"""冻结输入下对比算法与筛选补词，输出完整命令、二进制 hash 和评测报告。"""

import argparse
import json
import os
from pathlib import Path
import subprocess

from compare import fingerprint, metrics


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", required=True, type=Path)
    parser.add_argument("--candidate", required=True, type=Path)
    parser.add_argument("--lexicon", type=Path)
    parser.add_argument("--fixture", action="append", type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    fixture_root = Path(__file__).parent / "accuracy"
    fixtures = args.fixture or [fixture_root / name for name in
                               ("context-heldout.tsv", "docs-97-heldout.tsv", "natural-16-heldout.tsv")]
    domains = [Path(f"data/generated/dicts/{name}.qj") for name in
               ("idioms", "it_computing", "law", "finance", "animals", "ai")]
    paths = [args.baseline, args.candidate, *fixtures, *domains,
             Path("data/generated/dict.qj"), Path("data/generated/lm.qj"), Path("data/model/model.qjm")]
    if args.lexicon:
        paths.append(args.lexicon)
    inputs = [fingerprint(path) for path in paths]
    args.out.mkdir(parents=True, exist_ok=False)
    config = args.out / "offline.toml"
    config.write_text('[general]\nscheme = "pinyin"\n[predict]\nenabled = false\n[model]\nenabled = false\n')
    common = ["--config", str(config), "--dict", "data/generated/dict.qj",
              "--lm", "data/generated/lm.qj", "--neural", "data/model/model.qjm",
              "--eval-context", "app", "--misses", "1000"]
    for domain in domains:
        common += ["--extra-dict", str(domain)]
    profiles = {"baseline": (args.baseline, []), "algorithms": (args.candidate, [])}
    if args.lexicon:
        extra = ["--extra-dict", str(args.lexicon)]
        profiles.update({"selected": (args.baseline, extra), "combined": (args.candidate, extra)})
    commands, results = [], {}
    for index, fixture in enumerate(fixtures):
        for profile, (cli, extra) in profiles.items():
            for typo in ([False] if fixture.stem.startswith("context") else [False, True]):
                name = f"{index}-{fixture.stem}-{profile}-" + ("typos" if typo else "clean")
                command = [str(cli.resolve()), *common, *extra, "--eval-text", str(fixture)]
                if typo:
                    command += ["--eval-typos"]
                commands.append({"name": name, "command": command})
                (args.out / "commands.json").write_text(json.dumps(commands, ensure_ascii=False, indent=2) + "\n")
                with (args.out / (name + ".txt")).open("w") as stdout, (args.out / (name + ".log")).open("w") as stderr:
                    subprocess.run(command, stdout=stdout, stderr=stderr, check=True, timeout=600,
                                   env={**os.environ, "RUST_LOG": "info"})
                results[name] = metrics((args.out / (name + ".txt")).read_text())
                (args.out / "results.json").write_text(json.dumps(
                    {"inputs": inputs, "results": results}, ensure_ascii=False, indent=2) + "\n")
                print(name, results[name], flush=True)


if __name__ == "__main__":
    main()
