# 豆包主拼音词库与二元模型导出

独立的 Python 3 标准库工具，属于 `dict-convert` 的数据适配步骤，不进入 Core 或平台壳。不依赖豆包进程、账号或云端。按资源头识别音节表 type 11001 和主词库 type 11002，已验证豆包 macOS 1.1.0.5 的资源版本 20260318 / 20260313；其他版本需要重新验证。

从仓库根执行，`--out` 必须是不存在的新目录：

```sh
python3 tools/dict-convert/doubao/export.py \
  --resources '/Library/Input Methods/DoubaoIme.app/Contents/Frameworks/OimeEngine.framework/Versions/A/Resources/OimeEngineResources.bundle' \
  --out data/exports/doubao-test \
  --exclude-syllable fiao --exclude-syllable tei

cargo run --release -p glimmer-dict-convert --locked -- \
  --out-dir data/exports/doubao-test pack dict \
  --input data/exports/doubao-test/doubao.tsv --output doubao.qj \
  --name '豆包拼音词库（实验权重）' --data-version 20260313
```

| 文件 | 内容 |
| --- | --- |
| `doubao-raw.tsv` | 完整词条：词、原始读音/编码、u16 代价、u32 属性、音节 ID，保留原始语义字段 |
| `doubao-all.tsv` | 完整词条转换为三列权重表，包含数字 / 大写字母编码，供其他适配器使用 |
| `doubao.tsv` | 纯小写拼音三列表；过滤不兼容编码和显式排除音节，`lue/nue` 归一到 `lve/nve` |
| `doubao.dict.yaml` | 与 `doubao.tsv` 相同的词条、拼音和权重，附 Rime 词典头 |
| `syllables.json` | 全部 449 个编码 ID 的标准拼写和别名 |
| `manifest.json` | 原始资源 hash、记录数、过滤数、输出 hash、权重公式和参数；后续单独生成的 `.qj` 不在此清单内 |

`doubao-raw.tsv` 与 `doubao-all.tsv` 始终完整导出主词库。过滤仅作用于两个拼音兼容文件，不删除原始数据。没有导出 sys_bigram、纠错概率、用户词库、云词库或其余资源，不能把结果称作豆包所有词库。

原始 u16 数字越小越靠前；u32 包含属性位，不能当真实出现次数。兼容权重默认是 `max(1, round(1000000 * exp(-cost / 100)))`，由 `--frequency-scale` / `--frequency-anchor` 调整。这是供导入实验使用的单调映射，低权重会出现取整并列，不能还原原引擎排序。需要重新定标时从 raw 表转换，不从已取整权重反推。

可重复传 `--exclude <现有词库.tsv>` 生成补缺版；按词和规范化读音去重，原始完整表仍保留。比如当前 Glimmer 的六个领域是 idioms、it_computing、law、finance、animals、ai，应同时排除基础词库和这六本，而不是只排除基础库。

Glimmer 已有 TSV / Rime / `.qj` 导入器，不需要改引擎。用相同的公开导入函数在独立目录验证完整转换：

```sh
cargo run --release -p glimmer-dict-convert --example verify_import --locked -- \
  data/exports/doubao-test/doubao.tsv \
  data/exports/doubao-test/doubao.dict.yaml \
  target/doubao-import-check
```

第三个参数必须是新目录；验证会逐条比较导入后的文本、规范化读音、权重。也可以把第二个参数换成 TSV 或 `.qj`。这验证的是 Glimmer 导入器；未在 Rime 真机部署。码表头依据 [Rime 官方方案文档](https://github.com/rime/home/wiki/RimeWithSchemata)。

```sh
python3 -m unittest discover -s tools/dict-convert/doubao -v
```

测试用合成二进制，覆盖损坏文件、越界、未知音节、原字段保留、编码过滤、ü 归一、排重及失败清理。完整本机验证、准确率诊断和代码路径见 [文字输入分析](../../../docs/notes/doubao-text-input.md)。工具和导出的词库数据分开管理；完整数据保存在被忽略的 `data/exports/`，没有自动加入现有产品数据包或发布。

## 二元模型

`bigram.py` 从 type 11002 主库的 UID → 值偏移映射恢复词编号，从 type 11003 的六组 CSR 区间恢复普通二元、调节二元 / 三元、联想二元 / 三元和整句二元。`uids.tsv` 保留 UID 与文本，`raw-*.tsv` 完整保存各表的分数及标志；整句二元的分数按原读函数减去 1000，允许为负，不能混成次数。

```sh
python3 tools/dict-convert/doubao/bigram.py \
  --resources '/Library/Input Methods/DoubaoIme.app/Contents/Frameworks/OimeEngine.framework/Versions/A/Resources/OimeEngineResources.bundle' \
  --out data/exports/doubao-bigram

cargo run --release -p glimmer-dict-convert --locked -- \
  --out-dir data/exports/doubao-bigram pack lm \
  --input data/exports/doubao-bigram/lm-unigram.tsv data/exports/doubao-bigram/lm-bigram.tsv \
  --name '豆包普通二元兼容模型（合成计数）' --output lm.qj --data-version 20260313

cargo run --release -p glimmer-dict-convert --example verify_lm --locked -- \
  data/exports/doubao-bigram data/exports/doubao-bigram/lm.qj
```

兼容模型只使用普通二元分数。默认映射为 `max(1, round(100000000 * exp(-cost / 100)))`，按相同文本词对取最大权重去重；每个词的一元计数取“映射一元权重 / 后继合成计数之和”的较大值，确保后继质量不超过分母。两参数可通过 `--frequency-scale` / `--frequency-anchor` 显式调整。这是**分数重新定标后的兼容模型，计数不是原始语料次数，也没有恢复豆包完整引擎概率或 MLP 特征融合**；其余五组保留原始导出，未当成普通二元数据混入模型。

CLI 显式 `--lm <新模型.qj>` 测替换；`--lm <当前模型.qj> --lm-mix <新模型.qj> --lm-mix-weight 0.2` 测概率插值。插值在 `glimmer-lm::MixtureModel` 内按概率混合，未知词在相应模型质量为零，两边未知交回 Core；0 / 1 严格等价各自原模型。中间权重沿用主模型的上下文后继召回，只改变打分；新增词通过附加词库召回。没有默认启用到任何平台壳。

```sh
python3 tools/eval/doubao/compare.py \
  --migrated-lm data/exports/doubao-bigram/lm.qj \
  --lexicon data/exports/doubao-1010005/portable/full/doubao.qj \
  --out target/doubao-model-comparison
```

上述命令要求先构建 release CLI、备齐当前产品数据；顺序运行两组冻结样本（48 条手工诊断、199 条文档分层样本）的正常 / 单次错拼对照，输出命令、输入 hash、原报告、日志、JSON 指标。分层集取自 `996872c` 的已跟踪文档，按纯汉字片段的 SHA-256 每个长度桶取 40 条（3–5、6–10、11–15、16–20、21–40），200 条中 1 条无法转拼音，基线引擎统一冻结成 199 条；读音自动生成，未逐条人工校订，不是通用总体准确率。

本轮云词库按用户要求暂缓。二元迁移结果与限制见 [迁移对比报告](../../../docs/notes/doubao-bigram-migration.md)。

## 精选补词与成分概率

`curate.py` 不使用验收句筛词。第一个 `--reference` 是主词库，其余是当前启用领域；先排除已有文本，只保留 2–5 字和目标引擎支持的读音，再要求现有模型词计数 ≥100，或两份语料中各至少有 20 行支持。已分词的语料用 `--tokenized-corpus` 计完整 token，不能把跨词高频子串当词。

```sh
python3 tools/dict-convert/doubao/curate.py \
  --source data/exports/doubao-1010005/portable/full/doubao-raw.tsv \
  --frequencies data/generated/lm-unigram.tsv \
  --reference assets/lexicon/dict.tsv \
  --reference data/generated/dicts/idioms.tsv \
  --reference data/generated/dicts/it_computing.tsv \
  --reference data/generated/dicts/law.tsv \
  --reference data/generated/dicts/finance.tsv \
  --reference data/generated/dicts/animals.tsv \
  --reference data/generated/dicts/ai.tsv \
  --corpus data/corpus/lccc.txt --line-limit 200000 \
  --tokenized-corpus data/corpus/lccc.txt \
  --corpus data/corpus/zhwiki.txt --line-limit 20000 \
  --out data/exports/curated-evaluation
```

输出 `selected.tsv`（可独立导入）、`dict.tsv`（第一份主库加选中词）、`audit.tsv`（原始代价、参考计数、各语料支持）、`manifest.json`（规则、文件和语料样本 hash）。兼容权重取现有计数与样本观测次数的较大值；样本子串观测不是全量训练语料的 token 次数，不等于新模型概率。源表多读音按最低原始代价只留一条，原主库读音不改。

本机固定样本得到 6 词。仅加词库的定向首选 1/6→2/6，没有通用验收增益；必须另校准语言概率。把选中词写为 `词<TAB>次数<TAB>拼音`，交现有 `supplement` 合成成分接续，然后 `pack lm`，保持三元表一起打包：

```sh
target/release/glimmer-dict-convert --out-dir data/exports/curated-model \
  supplement --words /路径/六词-次数-拼音.tsv \
  --dict assets/lexicon/dict.tsv --lm data/generated/lm.qj
target/release/glimmer-dict-convert --out-dir data/exports/curated-model \
  pack lm --input data/exports/curated-model/lm-unigram.tsv \
  data/exports/curated-model/lm-bigram.tsv data/exports/curated-model/lm-trigram.tsv \
  --name '当前模型加精选词概率（评估版）'
cargo run --release -p glimmer-dict-convert --example verify_lm --locked -- \
  data/exports/curated-model data/exports/curated-model/lm.qj data/generated/lm.qj
```

第三个验证参数要求原模型的词编号、一元、二元、三元计数完整保留。用于应用的合并词库取 **curate 生成的 `dict.tsv`**，不取 supplement 那份：后者的分词词表会隐式读取全部领域，可能把当前未启用领域里的词误当成已存在而跳过。

校准后的 6 词定向首选为 6/6；这不是泛化准确率。新增独立文档组、上文组、长句组未见额外回退。算法改进、逐键耗时、数据局限和最终测试包见 [文字准确率记录](../../../docs/notes/input-accuracy.md)。
