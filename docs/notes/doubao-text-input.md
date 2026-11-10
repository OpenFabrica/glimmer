# 豆包文字输入、词库导出与 Glimmer 验证

2026-11-07。本轮目标是验证维护者提供的豆包输入法词库能否导出、接入 Glimmer，并准备供其他输入法导入的格式。语音已由用户确认可用，本轮没有修改语音、系统安装或用户配置；没有提交或发布。

## 已得到的结果

后续二元资源迁移已完成并进行了更广的对照，见 [二元模型迁移](doubao-bigram-migration.md)；云词库已按用户追加要求暂缓。下文保留主词库阶段的独立结果。

主拼音词库已完整导出 791,535 条词读音 / 编码记录，包含 777,945 个不同文本。这里不是 79 万个纯中文词：其中 83,572 条使用数字或大写字母编码。另有 57 条包含 Glimmer 音节表没有的 `tei`（55）或 `fiao`（2）。

过滤上述记录并规范化 `lue/nue` 后，Glimmer 拼音兼容版为 707,906 条；再排除基础库和当前六个领域库已有的 105,083 条词读音组合，补缺版为 602,823 条。原始完整表一直保留，没有因目标平台过滤而丢弃记录。

两个版本都已通过 Glimmer 的公开 `glimmer_dictionary::import::import` 路径实测。TSV、Rime 码表、`.qj` 三种输入分别写到独立目录，再用 `Dictionary` 读回，逐条比较全部文本、规范化读音与兼容权重；共六次全量验证通过。Glimmer Core 也实际加载两本词库运行了候选评测。没有默认启用到用户日常输入配置。

## 来源、格式与完整性

安装位置是 `/Library/Input Methods/DoubaoIme.app`，包版本 `1.1.0.5`。引擎与原安装包内载荷的 SHA-256 一致：

```text
OimeEngine
7ba480eaabbd4d99f6d63917d9fc208c81e8b1d1c38db22afa3795a46ceb8ed3

主拼音词库 991bca749d55，type 11002，资源头版本 20260313
27fb41523d0d8e9bdd3c475ff21756d32d1d8ecb80921785094251a16d2b4df0

音节表 0327c67597fd，type 11001，资源头版本 20260318
95f3f972ce33e907e5b1bbd8cc143fabeefe1339d8c56fbc3a144aed31ae0636
```

资源根为 `Contents/Frameworks/OimeEngine.framework/Versions/A/Resources/OimeEngineResources.bundle`。这些日期只表示资源头字段，不推断训练截止时间或软件发布日期。

主库外层为 48 字节头，923,907 个 10 字节 trie 节点（含最后一个哨兵）、11,962,154 字节值区、1,287,802 字节附加区。节点存音节 ID、首子节点和值偏移，范围以相邻节点为界。附加区有 32,351 项 UTF-16 字符映射。完整遍历 923,906 个非哨兵节点，覆盖全部 620,880 个非空值组。

每条值包含 u16 排序代价、u32 属性、u16 字索引字节数及字索引数组。所有记录均成功解码，全部编码 ID 有映射，未出现重复词读音组合或音节数与文字字符数不一致。449 个 ID 中包括 0–9、A–Z 共 36 个字面编码，其余 413 个是小写音节。

静态依据：`SysDict::LoadFile`（`0x1d5ac4`）校验 type 11002；`SysDictImpl::ReadItem`（`0x1d53b8`）读各字段；`WordIndexsToWordCode`（`0x1d6954`）把字索引映射为 UTF-16；`SyllableDict::GetNormalId`（`0x155950`）读取音节 ID。`associate::SysFreqCmp`（`0xd8f88`）优先较小的 u16，并检查 u32 属性位作修正。因此不能把 u32 当词频、也不能把 u16 原值直接当“越大越常用”的频次。

本轮复用已有 REA 证据包 `target/analysis/doubao-1010005-evidence.json` 并对同 hash 的 arm64 slice 使用 Xcode LLVM 只读反汇编。REA 重新打开时遇到旧会话 `cleanup_incomplete`，没有宣称本轮新建的 REA 会话成功。解码工具在 [tools/dict-convert/doubao/](../../tools/dict-convert/doubao/README.md)，完整资源未存入 Git。

## 导出与共享

完整测试产物在本机 `data/exports/doubao-1010005/portable/{full,supplement}/`：

| 文件 | 用途 |
| --- | --- |
| `doubao-raw.tsv` | 791,535 条完整原始词、读音 / 编码、代价、属性、音节 ID |
| `doubao-all.tsv` | 791,535 条三列词表，含字面编码，便于其他适配器继续处理 |
| `doubao.tsv` | 可给 Glimmer 导入的纯拼音词表；full 707,906 条，supplement 602,823 条 |
| `doubao.dict.yaml` | 同一兼容词表的 Rime 文本格式 |
| `doubao.qj` | 用项目现有打包器生成的 Glimmer mmap 词库 |
| `syllables.json` / `manifest.json` | 编码别名、来源 hash、版本、记录数、过滤数、转换参数及文本文件 hash |

Rime 词典使用 UTF-8、明确的 text / code / weight 列和词典头，格式依据 [Rime 官方文档](https://github.com/rime/home/wiki/RimeWithSchemata)。已验证 Glimmer 对这种 Rime 码表的导入，未验证 Rime 自身编译、方案部署和真机候选。其他输入法的二进制格式需要相应适配器，不能宣称这些文件能被所有输入法直接导入。

兼容权重采用 `max(1, round(1000000 * exp(-cost / 100)))`，为显式可调的实验映射。它保持代价方向，但取整会产生并列；不包含属性修正、二元语言概率、用户记录和模型重排，不能还原豆包候选顺序。分享时应同时提供 raw 表及参数，使接收方能重新定标。没有为导出的数据擅自指定新的开放许可证，也没有改变仓库其他数据的来源策略。

Glimmer 现有“词库”页可以导入 `.qj`、TSV 或 Rime `.dict.yaml`。命令行可先用 `--extra-dict <路径>` 隔离测试，无需替换主词库或重新打安装包。完整导出不包含 sys_bigram、纠错表、用户词库或云词库；type 12031 等其他资源仍需分别分析。

## 对准确率的实际影响

使用同一 release CLI、当前主库、六个已启用领域（idioms、it_computing、law、finance、animals、ai）、`lm.qj` 与本地 `model.qjm`。模型和主数据已与当前安装资源核对 hash。CLI 关闭云联想，不加载个人词库、不学习、不落用户数据。以下三组顺序运行，减少并发 CPU 争用；查询时间是 CLI 同步 CPU 完整查询，不能当 macOS 异步 Metal 逐键延迟。

自编诊断集在 [diagnostic.tsv](../../tools/eval/doubao/diagnostic.tsv)，共 48 条，44 条不超过 5 字，偏短词、偏技术，无上文。它是定位样本，不代表真实用户总体准确率。错拼由现有评测工具按固定 seed 给每条注入一处敲错。

| 加载配置 | 正常首选 | 单处错拼首选 | 正常 / 错拼平均查询 |
| --- | --- | --- | --- |
| 当前 Glimmer | 44/48（91.7%） | 26/48（54.2%） | 24.1 / 151.1 ms |
| 加豆包拼音兼容全量版 | 44/48（91.7%） | 26/48（54.2%） | 22.8 / 142.7 ms |
| 加豆包补缺版 | 44/48（91.7%） | 26/48（54.2%） | 22.1 / 146.5 ms |

这些时间来自单轮小样本，存在热缓存、运行顺序和测量波动，不能据此断言扩词加速。正常输入的 CLI 字位匹配率均为 96.1%，错拼均为 64.5%；这是工具对首条同字数整句按位置计分的口径，不是独立通用编辑距离 CER。

另做了 4 个明确指定词的覆盖探针 [coverage.tsv](../../tools/eval/doubao/coverage.tsv)：多模态、鸿蒙、熔断器、腾讯会议。当前引擎首选命中 2/4；两个新增词库均为 4/4，其中“多模态”“鸿蒙”从没有目标候选变为首选。这证明新增词库能参与实际候选生成，**它是针对缺口挑选的探针，不能用 50%→100% 宣称总体准确率提升**。

精确命令和全部 stdout / stderr 保存于 `target/analysis/doubao-text/portable-evaluation-commands.json`、`portable-*.txt`、`portable-*.log`。复现时先按工具 README 导出、打包，再运行：

```sh
target/release/glimmer-cli \
  --config target/analysis/doubao-text/offline.toml \
  --dict data/generated/dict.qj --neural data/model/model.qjm \
  --extra-dict data/generated/dicts/idioms.qj \
  --extra-dict data/generated/dicts/it_computing.qj \
  --extra-dict data/generated/dicts/law.qj \
  --extra-dict data/generated/dicts/finance.qj \
  --extra-dict data/generated/dicts/animals.qj \
  --extra-dict data/generated/dicts/ai.qj \
  --extra-dict data/exports/doubao-1010005/portable/supplement/doubao.qj \
  --eval-text tools/eval/doubao/diagnostic.tsv --misses 48
```

移除最后一个 `--extra-dict` 得到基线，换 full 路径测全量，加 `--eval-typos` 测敲错。`offline.toml` 只设置 `[general] scheme="pinyin"`、`[predict] enabled=false`、`[model] enabled=false`；CLI 通过显式 `--neural` 加载模型。CLI 不会自动按照配置的 domains 装领域库，必须明确传入。

## 为什么还需要排序与纠错工作

豆包文字链路包含按键错误概率和拼音语言概率（`Correct::MakeCorrect` / `CorrectDict::GetEMProb`）、本地 / 用户 / 云候选条件合并，以及统一特征重排。已有 REA `analyze_function` 证据 `ev_49fa011151cd924d477e367f8538ced57f2eaaf4831787363c76801e5ce7e118` 确认 `SortCandidatesByMLPModel` 调用 `CombinedFeature`、`MLPModel::CalcScoreByFeatureCombined` 与 `FilterBadCloudCandidate`。特征符号包括候选、纠错、系统二元、用户历史二元、云候选本地特征。静态调用证据不代表每次实际输入必定走该模型。

Glimmer 已有整句 n-gram、个人 n-gram、选词历史、错拼代价与本地神经整句重打分，不是从零补这些功能。当前值得继续验证的具体差异是：

1. **词级与整句重排的衔接。** `engine/query/mod.rs` 的词级候选按语言概率、读音份额和用户选择排序；`plain_sentence` 对已在词级出现的相同文本与读音保留词级位置。CharScorer 主要重打整句路径，尚非统一对全部候选重排。诊断中的“微明”“词频”“知道”已在现有库，却不是首选；无上文同音存在歧义，下一步应使用上文和个人选择评测，而非把这些例子直接定为缺词。
2. **长串非法拼音的召回。** 整段编辑纠错只接受 4–24 个字母，合法音节替换另有路径。长输入中一次字母敲错形成非法片段时，仍可能无法召回目标。扩词没有改变这些纠错边界，本轮错拼命中率因此没有变化。
3. **新增词的语言概率。** 只把词加到 Dictionary，不会自动给现有 `lm.qj` 增加对应上下文统计。本轮只转换词权重，没迁移豆包二元模型或重训 Glimmer 模型。应先用有代表性的留出输入集定标，再决定如何给新词建模。

后续优先顺序：将补缺版作为可开关附加库；收集并人工确认独立的正常 / 错拼 / 上下文 / 个人词留出集；分开衡量 top-K 召回、首选排序、正常误纠率和延迟；再决定迁移二元数据或调整候选重排。本轮没有修改现有排序、纠错算法或默认产品词库。

## 验证记录

- Python 11 个合成数据单测通过；未将完整产品词库加入测试或 Git。
- 两种词库 × 三种文件格式，六次真实全量导入及字段一致性检查通过。
- release `glimmer-dict-convert` 和 `verify_import` 构建通过；`cargo fmt --all -- --check`、示例目标 Clippy `-D warnings` 通过。
- 词库 crate 测试 30 项通过，1 项原有忽略；结果见本机 `target/analysis/doubao-text/dictionary-tests.log`。
- 三组 × 正常 / 错拼 / 覆盖探针的九次 Core 评测完成。未测豆包自身同题准确率、Rime 真机部署、Glimmer 图形界面导入和更大留出集，未发布或修改日常配置。
