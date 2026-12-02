# 微明词库源数据

这是微明自己的词库来源，从「输入法字词库_分类整理版」数据包拷入（2026-09-05），只去掉了与 TSV 内容相同的 TXT 副本；
目录与文件名改成了 ASCII（GitHub 链接、各平台 shell 都省事），对照：`00_说明与校验 → 00_meta`、`01_标准字库 → 01_characters`、
`02_通用词库 → 02_common`、`03_领域词库 → 03_domains`、`04_网络用语_待采集 → 04_internet_slang`、`05_英文词库 → 05_english`，
文件名同理（`现代汉语常用词 → modern_chinese_common_words`、领域按英文名）。`00_meta/SHA256SUMS.txt` 里记的是原始文件名与校验值。
数据包自身的说明见 [README.md](README.md)，英文部分见 [05_english/README.md](05_english/README.md)，
各来源许可证原文在 `00_meta/` 与 `05_english/sources/`。

## 怎么变成输入法用的词库

```bash
# 1. 第一遍：写初版 dict.tsv，并列出要交给 LLM 定读音的词：没有拼音的领域词里含多音字的，以及常用词表里含多音字的
#    （常用词表自带的拼音对多音字有错，如 重庆 zhong4'qing4，所以也要标；标注与原表不同时标注为主读音，原表读音降权保留）
cargo run --release -p glimmer-dict-convert -- lexicon --emit-ambiguous data/generated/lexicon-ambiguous.txt
# 2. 多音字词交给 LLM 标读音（可中断续跑；结果 data/generated/pinyin-llm.jsonl，不进 git，发布时作为 Release 附件保存）。
#    这份定主读音。2026-09-22 之前的它是从已发词库反推的、每词一个读音，一直沿用：重标一遍时模型会把少数词的主读音改错（不对称 bu dui chen）。
#    2b. 多读音另标一份 pinyin-readings.jsonl：去掉声调后拼法不同的常用读法全列出并给占比（一行 yi hang 一行字 / yi xing 一行人，
#    主角 zhu jue / zhu jiao 这类口语读法也列）。lexicon --pinyin-readings 只在列表含主读音时采用，每个读音一条、按占比分词频。
#    2026-09-22 那份：7.2 万词先整批标一遍，词库词频 ≥ 200、含多音字的 1.6 万个 2–4 字常用词再用现在的提示词重标覆盖
cargo run --release -p glimmer-gloss-gen -- pinyin
cargo run --release -p glimmer-gloss-gen -- pinyin --words <词表> --out data/generated/pinyin-readings.jsonl
# 3. 用初版词库分词、统计语料词频（基础词库里语料一次都没切出来的词，如 一行 总被切成 一 / 行，按成分二元合成次数，下一遍 lexicon 才有真实词频）（语料在 data/corpus/，见 docs/design/landscape.md）
cargo run --release -p glimmer-dict-convert -- bigram data/corpus/*.txt
# 4. 第二遍：带标注与词频写最终 dict.tsv；再统计一次语料让分词用上真实词频
#    领域词同时拆出：语料里 ≥ 50 次（--domain-keep-min）的留在 dict.tsv，其余按来源文件各写一本 dicts/<领域>.tsv + dicts/<领域>.qj（带 META）；
#    bigram / mine 分词时会自动把 dicts/*.tsv 一起当词表，所以拆分不影响语言模型
cargo run --release -p glimmer-dict-convert -- lexicon --pinyin data/generated/pinyin-llm.jsonl --pinyin-readings data/generated/pinyin-readings.jsonl --frequency data/generated/lm-unigram.tsv
cargo run --release -p glimmer-dict-convert -- bigram data/corpus/*.txt
# 4b. 语料挖词库没收的高频词（分词落成连续单字的段），mine 自带虚词规则 + 相邻字对 PMI≥3 过滤（--min-pmi 调，
#     --candidates 可跳过扫语料只重过滤）：写 oov-candidates.tsv（原始）、oov-filtered.tsv（过滤后，拷成 assets/lexicon/mined_words.tsv）、
#     oov-words.txt（交 gloss-gen pinyin 标音）；lexicon 加 --extra-words 并入，然后重跑一次 bigram。
#     注意 PMI 用当前的一元表：并入挖出的词并重跑 bigram 之后单字次数会变，再挖一遍结果不同是正常的
cargo run --release -p glimmer-dict-convert -- mine data/corpus/*.txt
cp data/generated/oov-filtered.tsv assets/lexicon/mined_words.tsv
cargo run --release -p glimmer-dict-convert -- lexicon --pinyin data/generated/pinyin-llm.jsonl --pinyin-readings data/generated/pinyin-readings.jsonl --frequency data/generated/lm-unigram.tsv --extra-words assets/lexicon/mined_words.tsv
# 4c. 短语层：常用词表是词典词头，不收 我的 / 好的 / 不知道 / 有没有 这类人会整块打的组合。phrases 从 4 步统计出的 bigram 表取相邻两词、
#     扫语料取相邻三词（两遍），总次数与对话语料（--dialogue，缺省 lccc.txt）次数都 ≥ 2000（--min-count）、边界像话（不以 的了着 开头、不以 不没很也都 与数词结尾）、词库没有的写 phrases.tsv，
#     读音由成分词拼出不用再标；人工过一遍拷成 assets/lexicon/phrases.tsv，与 mined_words.tsv、brand.tsv（品牌词 微明）一起 --extra-words 并入，再重跑 bigram。
#     词库已并入过短语时重跑要加 --refresh assets/lexicon/phrases.tsv（先把上次的短语从分词词表摘掉，否则 我的 是一个词、挖不出 我 + 的）
cargo run --release -p glimmer-dict-convert -- phrases data/corpus/*.txt   # 重跑：--refresh assets/lexicon/phrases.tsv
cp data/generated/phrases.tsv assets/lexicon/phrases.tsv
cargo run --release -p glimmer-dict-convert -- lexicon --pinyin data/generated/pinyin-llm.jsonl --pinyin-readings data/generated/pinyin-readings.jsonl --frequency data/generated/lm-unigram.tsv --extra-words assets/lexicon/mined_words.tsv --extra-words assets/lexicon/phrases.tsv --extra-words assets/lexicon/brand.tsv --extra-words assets/lexicon/domain_words.tsv --extra-words assets/lexicon/mixed_words.tsv --extra-words assets/lexicon/common_words.tsv --extra-words assets/lexicon/04_internet_slang/slang_words.tsv
#     语言模型不把短语当 token 统计（那样 而 + 是 的二元证据没了，二十 会压过 而是）：--phrases 让分词跳过短语、统计完按成分合成它们的计数，
#     短语在整句与词级排序里的得分与原来走两个词的路径完全一样，只是多了个能整块选的词（见 tools/dict-convert/src/bigram.rs 模块注释）
cargo run --release -p glimmer-dict-convert -- bigram --phrases assets/lexicon/phrases.tsv --phrases assets/lexicon/domain_words.tsv --phrases assets/lexicon/common_words.tsv --phrases assets/lexicon/04_internet_slang/slang_words.tsv --brand assets/lexicon/brand.tsv --brand assets/lexicon/mixed_words.tsv data/corpus/*.txt
# 4d. 领域词：输入日志里选过、词库与短语层都没有、但公开语料里出现过的词（对齐 / 后端 / 词库 / 候选框），人工挑进 assets/lexicon/domain_words.tsv（词\t次数\t拼音，
#     次数用语料次数，不到 20 的按 20；只在日志里出现的不进基础词库，留在个人词库）。语言模型里它们**也走 --phrases 的合成路**：
#     语料里只有几十次的词当 token 统计会把成分词的二元证据吸走（词库 77 次，词 + 库 的路径没了，反被 词哭 压过），合成计数则整句得分与原路径一样，词级多一个能整块选的词。
#     见 docs/notes/domain-words.md
# 4e. 中英混杂词（C盘 / B站 / U盘 / T恤 / yyds / 打call）：assets/lexicon/mixed_words.tsv（词\t次数\t拼音，字母音节 + 汉字拼音），
#     与 phrases / domain_words 一样走 lexicon --extra-words；语言模型走 bigram --brand 直接写一元（--phrases 的合成要成分词在语料里，C 不是 token）。
#     拉丁字母 / 数字自成一个音节、读音就是它的小写形式（tools/dict-convert/src/syllable.rs），给定读音以本表为准（U盘 读 you pan）。
#     2026-09-22 之前这条路是断的：Unihan 里字母没有读音，lexicon 把含字母的词整条丢掉（dropped），旧 dict.tsv 里那 15 条是手工插的
#     次数对着同音竞争词定：C盘 8000 > 裁判 5416 可以抢首选；B站 要 40000：本站 7533 次里六成在句首（维基页脚），--brand 的句首二元按八分之一算，得盖过 4562；B股 / H股 / G盘 / F盘 / X光 压到几百，别压过 不顾 / 回顾 / 光盘 / 翻盘 / 星光。
# 4f. 补充常用词（取餐 / 弹出 / 这时 / 播放器 / 一十 这类：一个成分是高频虚字或已成词，mine 与 phrases 都挖不到）：assets/lexicon/common_words.tsv（词\t次数\t拼音），
#     见 docs/notes/common-words.md。gaps 拿许可清楚的外部词表当白名单（CC-CEDICT CC BY-SA 4.0、jieba dict.txt MIT，都不进仓库，用时现下），
#     列出词库与语言模型都没有的词，次数按 lm.qj 里成分二元合成（与 --phrases 同一公式）；人工审过拷进 common_words.tsv。
#     和 domain_words 一样走 lexicon --extra-words 与 bigram --phrases（上面两条命令已带上）。
#     第二轮（2026-10-19）门槛放宽到 CEDICT ≥ 50 次、jieba 独有词 ≥ 150 次，另审 CEDICT 20–49 次的词与叠字；人工清单（每行一个词）用
#     gaps --min-count 0 合成次数，不到 20 按 20；第一轮丢掉的词不收，审核与数字见 common-words.md「第二轮」。
#     第三轮（2026-12-02）重审第二轮没收的 CEDICT 词（合成次数 ≥ 200 里最高的 2,800 条），收常识性的机构 / 学科 / 职务词与专名，
#     含数词、合成次数超过 2000 的不收；见 common-words.md「第三轮」。
curl -sSL https://www.mdbg.net/chinese/export/cedict/cedict_1_0_ts_utf-8_mdbg.txt.gz | gunzip | grep -v '^#' \
  | awk '{ s=$0; if (match(s, /\[[^]]*\]/)) { py=substr(s, RSTART+1, RLENGTH-2); if (py ~ /[A-Z]/) next; gsub(/u:/, "v", py); gsub(/[0-9]/, "", py); print $2 "\t" py } }' > data/generated/cedict-words.tsv
curl -sSL https://raw.githubusercontent.com/fxsjy/jieba/master/jieba/dict.txt | cut -d' ' -f1 > data/generated/jieba-words.txt
cargo run --release -p glimmer-dict-convert -- gaps data/generated/cedict-words.tsv data/generated/jieba-words.txt   # → data/generated/gap-candidates.tsv
#     没有语料时（只有发布的 lm.qj）用 supplement 增量补：把 common_words.tsv 并进 dict.tsv、在 lm.qj 上合成计数写回 lm-*.tsv，再打包（第 6 步）；
#     结果与全量重跑一致，已有的词跳过，重复跑幂等。AI 领域词库要按新的主词库重新排除一次（5b）
cargo run --release -p glimmer-dict-convert -- supplement --words assets/lexicon/common_words.tsv   # 读 assets/lexicon/dict.tsv + data/generated/lm.qj
cp data/generated/dict.tsv assets/lexicon/dict.tsv
cargo run --release -p glimmer-dict-convert -- pack lm --name "微明语言模型（中文维基 + LCCC，微明词库分词）" --license "CC-BY-SA-4.0 AND MIT" --attribution "中文维基百科（CC BY-SA 4.0）；LCCC（清华大学 CoAI，MIT）"
# 4g. 网络用语与聊天短语：assets/lexicon/04_internet_slang/slang_words.tsv（词\t次数\t拼音，汉字词；含字母的在 mixed_words.tsv）。
#     与 domain_words / common_words 一样走 lexicon --extra-words 与 bigram --phrases，4c 那两条命令里加上它。
#     候选表与收词标准见 04_internet_slang/README.md，做法与前后数字见 docs/notes/internet-slang.md
# 5. 英文词表：两遍。第一遍没有词频表、全收；取第一列（一列单词）给 english_frequency.py 算词频（写 小写词\t词频）；
#    english-case 从 FineWeb 训练语料数每个原样写法的次数，定同词几种大小写谁当缺省；第二遍带 --frequency 与 --case-counts，
#    wordfreq 不认识的撇号词不收、词频为 0 的给底值 Zipf 3。展示写法 07_display_forms.tsv 是 --display-forms 的缺省值（替换同词的其他大小写写法），不当源表传
cargo run --release -p glimmer-dict-convert -- english assets/lexicon/05_english/00_all_words.tsv
cut -f1 data/generated/english.tsv > data/generated/english-words.txt
uv run tools/corpus/english_frequency.py data/generated/english-words.txt -o data/generated/english-frequency.tsv
cargo run --release -p glimmer-dict-convert -- english-case data/corpus/en/train/fineweb.txt   # 语料由 tools/corpus/english_corpus.py 生成
cargo run --release -p glimmer-dict-convert -- english assets/lexicon/05_english/00_all_words.tsv --frequency data/generated/english-frequency.tsv --case-counts data/generated/english-case.tsv
#    误拼表跟着词表重生成（英文语言模型 lm-en.qj 的统计与打包命令见 docs/notes/crate-notes.md 的 tools/dict-convert）
cargo run --release -p glimmer-dict-convert -- english-misspellings
# 5b. AI 与软件开发独立领域词库：生成主词库之后跑，不能用 --extra-words 并入主词库
cargo run --release --locked -p glimmer-dict-convert -- ai --exclude data/generated/dict.tsv --corpus assets/lexicon/ai/corpus.txt --corpus assets/lexicon/ai/development.txt
# 6. 打包（bundle.sh 会自动做；领域词库的 .qj 第 4 步已经写好，bundle.sh 直接拷进 Resources/dicts/）
cargo run --release -p glimmer-dict-convert -- pack dict --name 微明基础词库 --license "MIT AND Unicode-3.0 AND CC-BY-SA-4.0"
```

读音来自 Unihan（`data/unihan/Unihan_Readings.txt`，从 https://www.unicode.org/Public/UCD/latest/ucd/Unihan.zip 解出，Unicode License v3）；
多音字词的读音由 LLM 标注后逐字对照 Unihan 校验。最终的基础词库 `dict.tsv` 与拆出的领域词库 `dicts/*.tsv` 也随仓库放在这个目录，没有语料和 API 也能直接打包。
