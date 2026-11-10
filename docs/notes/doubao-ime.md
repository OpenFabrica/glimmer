# 豆包输入法 1010005 分析与语音实验

分析日期：2026-11-07。对象是本机 `DoubaoImeInstaller_v1010005.app`，版本 `1.1.0.5`。先静态分析，再使用用户本人完成登录的会话进行短音频测试，没有调用其他账户。

## 结论与证据边界

文字输入有本地按键 / 拼音纠错、用户词和云端候选的合并，以及 MLP 排序入口。它不是只有一个大模型接口。
语音使用 SAMI 流式 ASR，存在实时草稿、two-pass 修订、最终 VAD 结果与客户端后处理。云端协议已通过生成语音实际转写；模型结构、训练数据和总体准确率没有被还原或测定。

安装器里 `Contents/Resources/DoubaoIme.zip` 是真正的输入法载荷，SHA-256：

```text
b5607a7b413649da14bc83575638f8af619534ff18f740565dde719d973bd1d2
```

核心 `OimeEngine.framework/Versions/A/OimeEngine` 的 SHA-256 为 `7ba480eaabbd4d99f6d63917d9fc208c81e8b1d1c38db22afa3795a46ceb8ed3`；主程序 `DoubaoIme` 为 `5b48748fa6394811cba0f8c05905ffebb9a2cd02faf6d47b26deb3d9b86247e0`。本次反编译选择 arm64。

## 文字输入准确率如何提升

REA 的 `analyze_function` 确认 `OimeEngine` 的 `Correct::MakeCorrect`（`0x196afc`）依次调用：

```text
NeedCorrect → CalcInputPosProb → MakeKeyCorrect → CalcRawStringScore
            → MakePyCorrect → AdjustPyScore → FilterBadCorPys
```

`CorrectDict::GetEMProb`（`0x1b6d98`）按纠错类型、输入字母与前文字符查错误模型表；同时能找到 `GetLMProb / GetPyUniProb / GetPyBiProb`。这支持「错误概率与语言概率共同参与」的判断，具体分数融合权重仍未确认。

`new_session::ShouldPromoteLocalOrUserOverCloudCorrect`（`0x193238`）根据候选类型和条件决定是否提升本地 / 用户词，说明云端纠错并非无条件覆盖本地首选。资源包括 `correct.dat`、`incorrect_syllable.dat`；接口携带 `CorrectSyllableInfo`，能把改过的音节对应到候选词位置。

REA 对 `new_session::SortCandidatesByMLPModel`（`0x191654`）的分析还确认了 `CombinedFeature`、`MLPModel::CalcScoreByFeatureCombined` 和 `FilterBadCloudCandidate` 调用；符号库存有 `MicroMlp::Run`（`0x2548fc`）及 `.micro / .micro.x64` 资源。存在这些代码不能单独证明某次用户输入使用了它，也不能从 `old_900M` 命名推断模型参数量。完整词库导出和 Glimmer 对照验证见 [文字输入分析](doubao-text-input.md)。

对 Glimmer 的启示是先分别测「正常输入首选率」「敲错后的恢复率」「纠错误伤率」「个人词命中」和候选延迟，再判断要改错误模型、词库、上下文还是重排。本任务只分析文字链路，没有修改现有拼音排序。

## 语音链路

```mermaid
flowchart LR
    A[麦克风] --> B[音频转换与分帧]
    B --> C[SAMI 会话]
    C --> D[实时草稿]
    D --> E[two-pass 修订]
    E --> F[VAD 最终结果]
    F --> G[客户端预览与上屏]
```

主程序中 `ASRAudioEngine` 实现了 `captureOutput:didOutputSampleBuffer:fromConnection:`；`ASRManager` 管理录音、等待 full VAD、停止与回调。`SAMIHandle` 的 `finishASR` 路径最终通过 `SAMICore setProperty:withId:` 提交停止要求。程序同时包含在线 / 离线融合和离线模型装载代码，但本次没有验证离线识别。

实际设置界面显示：长按 Fn 录音、右 Option 免按模式、实时上屏、智能文字整理、离线模型下载入口。这里是界面观察，不代表这些功能全部做过端到端测试。

引擎里存在 `getASRUserWords / getASRGlobalContext`、`addASRResultNERResponse / addASRModifyPairNERResponse`、`asrOnFuzzyMethod / asrOnNGramMethod`。随包 ASR 资源对应错误字表、n-gram 和免改词表。因此服务端 ASR、个人上下文与客户端纠错是不同环节；当前 Glimmer 实验未复制这些模型或词表。

## 已恢复的网络协议

主程序字符串的 xref → `sub_100bc7664` 确认两个连接地址：

- `wss://frontier-audio-ime-quic.doubao.com/api/v1/ws`
- `wss://frontier-audio-ime-ws.doubao.com/ocean/api/v1/ws`

第二个地址已完成真实转写。前者仅验证过 WebSocket 建连与 StartTask，尚未做完整音频测试。名称带 quic 不证明普通 WebSocket 测试使用了 QUIC。

`sub_100bb8eec` 读取 `proto-version`、`sdk-version`、`x-tt-token`；`sub_100bc63d0` 把 header / query 交给连接池。仅凭安装包内应用标识不能代替本人登录会话。

请求 serializer `sub_100a0846c` 恢复出的字段：

| 字段号 | 内容 | wire type |
| --- | --- | --- |
| 1 | token（可选，当前会话测试使用请求头鉴权） | 2 |
| 2 | appkey | 2 |
| 3 | namespace，ASR 为 `ASR` | 2 |
| 4 | version | 2 |
| 5 | event | 2 |
| 6 | JSON payload | 2 |
| 7 | 二进制音频 | 2 |
| 8 | task_id | 2 |
| 9 | 序号字段，原始名称尚未确认 | 0 |
| 10 | session_id | 2 |

`BuildStartSessionToPb`（`0x100308d3c`）、`BuildAudioDataToPb`（`0x1003096ec`）和 FinishSession builder（`0x1003091c4`）补充了消息阶段。测试使用 16 kHz、单声道、PCM16，20 ms 一块；不要求使用安装包中的 `speech_opus` 编码器。

回复字段 1 是 task_id、4 是 event、5 是 status_code、6 是 status_text、7 是 JSON payload。真实转写回复的 `results[0]` 是格式化文本，第二项可能是无标点原始文本，两项不能相加。最终回调可在修订后带 `is_vad_finished=true`，随后收到 `SessionFinished`。

## 实测

| 测试 | 观察 |
| --- | --- |
| 无凭证连接 | 两地址都返回 HTTP 101 |
| 无应用标识进入会话 | `40000000`，缺少 app key |
| 有应用标识、无本人会话 | `40200001`，userID 或 appID 为空 |
| 本人登录会话 + 原始 Protobuf | StartTask / StartSession / SessionFinished 均 `20000000` |
| 同一音频经 Glimmer Rust 会话 | 首个非空文本 575 ms；停录到最终结果 379 ms |

测试输入为系统 Tingting 生成的约 8.06 秒普通话：

> 你好，这是微明输入法的语音输入测试。明天下午三点开会，请记得带上电脑。

最终输出：

> 你好，这是微铭输入法的语音输入测试。明天下午 3 点开会，请记得带上电脑。

品牌词「微明」错成「微铭」，数字被规范化。单条合成语音不能代表真人、口音、噪声、中英混说的准确率；本次没有把这条样本换算成总体准确率，也未验证热词修正。

## Glimmer 实现

`glimmer-speech` 是新增顶层 crate：语音会话与私有传输边界，接收 PCM、返回 `SpeechEvent`，不依赖 UI、麦克风或拼音引擎。只有 macOS 壳依赖它。共享配置保留纯数据 `SpeechConfig`，不会给 Windows DLL / Linux 增加 ASR 网络依赖。

macOS 的 `voice/capture.m` 只做权限、AVAudioEngine 与 PCM 转换；`host/voice` 负责预览和资源释放，IMK 控制器只处理开始、停止与取消，实时显示 marked text，结束后自动提交一次最终文字。语音文本不当成拼音候选记词频。

```mermaid
stateDiagram-v2
    [*] --> Starting: 快捷键
    Starting --> Recording: 麦克风就绪
    Recording --> Finishing: 松开长按键或免按模式任意键
    Finishing --> Ready: SessionFinished
    Ready --> [*]: 自动上屏
    Starting --> [*]: Esc / 失焦 / 错误
    Recording --> [*]: Esc / 失焦 / 错误
    Finishing --> [*]: Esc / 失焦 / 错误
    Ready --> [*]: Esc / 失焦
```

实验开关默认关闭；仅支持 macOS。鉴权文件是本机 600 权限 JSON，包含 `app_key`、`headers`、`query`，可选 `session_payload` 覆盖实验请求。实现不自动读取豆包账户存储，不包含共享服务密钥、不自动登录、不承诺私有协议兼容或自动刷新登录态。

协议单测：`python3 -m unittest discover -s tools/speech -v`。
Rust：`cargo test -p glimmer-speech -p glimmer-platform`。
真实音频：`cargo run -p glimmer-speech --example transcribe -- /绝对路径/会话.json /路径/16k-mono.pcm`。
Python 对照：`uv run tools/speech/probe.py --auth-file /绝对路径/会话.json --audio /路径/16k-mono.wav`。

REA 的带 SHA-256 证据导出保存在本机 `target/analysis/doubao-1010005-evidence.json`，含反编译伪代码、调用与字符串证据。伪代码不是源代码，Hopper 的完整函数 body ranges 与部分间接调用仍未知；本报告仅对列明的机制和实测负责。

## 真人测试重复问题与修复

本人麦克风测试只说一次「你好，你能做什么」，却上屏两遍。用同句合成音频加 2 秒前导静音复现：草稿区间为 1.772–4.582 秒，two-pass 将最终区间修订为 0–5.00325 秒。旧实现以起点为 key 拼接，将同一音频的两次结果误作两段。

修复改为用新结果替换重叠音频区间，仅保留不相交的片段；不会按文字去重，因此真正说两遍仍保留。修前、修后均走真实云端，最终文字从「你好，你能做什么？你好，你能做什么」变为「你好，你能做什么？」；修后首草稿 3096 ms（含前导静音），停录到定稿 199 ms。回归测试覆盖起点修订和不同时段的有意重复。

2026-11-07 再次核对豆包设置：长按 Fn、右 Option 免按、任意键结束、实时文字。微明设置「快捷键」页据此补上两种模式，可录制 Fn、右 Option 或组合键，Delete 清除；默认值分别是 fn / right_option。旧配置的 ⌃⌥R 保留为免按键。长按延迟 180 ms，Fn 快点和组合键不会开启录音。微明未实现豆包的跨输入法全局唤起、离线模型或智能润色。
